//! Loads images on threads of their own, since a server can take its time.

use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, PoisonError};
use std::thread;

use nagira_core::images::{ImageSource, read_image};
use rune::{Image, ImageCache, ImageLimits, SurfaceFit, Waker, probe_raster};

use super::svg;

/// How many images from the web load at a time.
const WEB_THREADS: usize = 4;

/// How many images from files load at a time. They have threads of their own, so that no server keeps them waiting.
const FILE_THREADS: usize = 2;

/// How large the file of an image can be.
const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// How many bytes the frames of an animation can take. Those of a longer one are decoded while it plays.
const MAX_FRAMES: u64 = 16 * 1024 * 1024;

/// How wide an image is kept, in points at the default zoom: the page is not wider.
const WIDEST: f32 = 752.0;

/// How many pixels are kept for a point, for screens that show that many.
const PIXELS_PER_POINT: f32 = 2.0;

/// How tall an image can be that is reduced to [`WIDEST`], in points.
const TALLEST: f32 = 4096.0;

/// Loads images.
#[derive(Clone)]
pub(super) struct Loader(Arc<Shared>);

struct Shared {
    web: Queue,
    files: Queue,
    /// What has ended, with no image if it failed.
    ended: Mutex<Vec<(Job, Option<Loaded>)>>,
    /// Counts the stops. A job from before the last one is not wanted.
    stops: AtomicU64,
    cache: ImageCache,
    /// Whether the cache has woken the app since [`Loader::take_drawable`]. It does when the graphics card has got a
    /// large image, which is left out of the page until then.
    is_drawable: Arc<AtomicBool>,
    wake: Waker,
    threads: Once,
}

#[derive(Default)]
struct Queue {
    /// What is to be loaded, the latest last. That goes first: it is for the rows in view now.
    jobs: Mutex<Vec<Job>>,
    has_job: Condvar,
}

/// An image and its size in points.
pub(super) type Loaded = (Image, [f32; 2]);

struct Job {
    source: ImageSource,
    stops: u64,
}

impl fmt::Debug for Loader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Loader").finish_non_exhaustive()
    }
}

impl Loader {
    pub(super) fn new(wake: Waker) -> Self {
        let is_drawable = Arc::new(AtomicBool::new(false));
        let cache_wake: Waker = {
            let (is_drawable, wake) = (is_drawable.clone(), wake.clone());
            Arc::new(move || {
                is_drawable.store(true, Ordering::SeqCst);
                wake();
            })
        };
        Self(Arc::new(Shared {
            web: Queue::default(),
            files: Queue::default(),
            ended: Mutex::default(),
            stops: AtomicU64::new(0),
            cache: ImageCache::new(cache_wake),
            is_drawable,
            wake,
            threads: Once::new(),
        }))
    }

    /// Starts to load the image at `source`.
    pub(super) fn load(&self, source: ImageSource) {
        let shared = &self.0;
        shared.threads.call_once(|| self.start_threads());
        let stops = shared.stops.load(Ordering::SeqCst);
        let queue = match source {
            ImageSource::Web(_) => &shared.web,
            ImageSource::File(_) => &shared.files,
        };
        lock(&queue.jobs).push(Job { source, stops });
        queue.has_job.notify_one();
    }

    /// Makes what was asked for so far not wanted.
    pub(super) fn stop(&self) {
        self.0.stops.fetch_add(1, Ordering::SeqCst);
        lock(&self.0.web.jobs).clear();
        lock(&self.0.files.jobs).clear();
    }

    /// Takes what has ended since the last time and is still wanted.
    pub(super) fn arrived(&self) -> Vec<(ImageSource, Option<Loaded>)> {
        let ended = std::mem::take(&mut *lock(&self.0.ended));
        let wanted = ended.into_iter().filter(|(job, _)| self.0.wants(job));
        wanted.map(|(job, loaded)| (job.source, loaded)).collect()
    }

    /// Whether the page has to be drawn again for an image that could not be drawn before.
    pub(super) fn take_drawable(&self) -> bool {
        self.0.is_drawable.swap(false, Ordering::SeqCst)
    }

    /// An image decoded by the cache of this loader.
    #[cfg(test)]
    pub(super) fn decode_now(&self, bytes: Vec<u8>) -> Image {
        self.0.decode(bytes).expect("an image").0
    }

    fn start_threads(&self) {
        for index in 0..WEB_THREADS + FILE_THREADS {
            let shared = self.0.clone();
            let work = move || {
                let is_web = index < WEB_THREADS;
                shared.work(if is_web { &shared.web } else { &shared.files });
            };
            let thread = thread::Builder::new().name("nagira-images".to_owned());
            if let Err(err) = thread.spawn(work) {
                tracing::warn!("cannot start a thread for images: {err}");
            }
        }
    }
}

impl Queue {
    /// Waits for a job.
    fn next(&self) -> Job {
        let mut jobs = lock(&self.jobs);
        loop {
            if let Some(job) = jobs.pop() {
                return job;
            }
            let wait = self.has_job.wait(jobs);
            jobs = wait.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Shared {
    fn wants(&self, job: &Job) -> bool {
        job.stops == self.stops.load(Ordering::SeqCst)
    }

    /// Does the jobs of `queue` as they come, for as long as the app runs.
    fn work(&self, queue: &Queue) {
        loop {
            let job = queue.next();
            // A panic in a decoder ends that image alone.
            let load = panic::catch_unwind(AssertUnwindSafe(|| self.load(&job)));
            let loaded = load.unwrap_or_else(|_| Err("the decoder panicked".to_owned()));
            let loaded = loaded
                .inspect_err(|err| tracing::debug!("cannot show an image: {err}"))
                .ok();
            lock(&self.ended).push((job, loaded));
            (self.wake)();
        }
    }

    fn load(&self, job: &Job) -> Result<Loaded, String> {
        let bytes = match &job.source {
            ImageSource::File(path) => {
                read_image(path, MAX_BYTES).map_err(|err| err.to_string())?
            }
            ImageSource::Web(address) => {
                nagira_platform::download(address, MAX_BYTES, &|| self.wants(job))
                    .map_err(|err| err.to_string())?
            }
        };
        self.decode(bytes)
    }

    /// Decodes an image. A photo with more pixels than the page shows is reduced.
    fn decode(&self, bytes: Vec<u8>) -> Result<Loaded, String> {
        let bytes: Arc<[u8]> = bytes.into();
        let limits = ImageLimits::new()
            .with_max_encoded_bytes(MAX_BYTES)
            .with_stream_animations_over(MAX_FRAMES);
        let is_wide = probe_raster(&bytes, limits).is_ok_and(|probe| {
            let [width, _] = probe.upright_size.unwrap_or(probe.encoded_size);
            width as f32 > WIDEST * PIXELS_PER_POINT
        });
        let image = if is_wide {
            let room = [WIDEST, TALLEST];
            let fit = SurfaceFit::Fit;
            self.cache
                .load_resized_with_limits(bytes.clone(), room, PIXELS_PER_POINT, fit, limits)
        } else {
            self.cache.load_with_limits(bytes.clone(), limits)
        };
        image.wait().map_err(ToString::to_string)?;
        let size = image.intrinsic_size().ok_or("the image has no size")?;
        // An SVG is drawn again if it has text. Only the first time tells its size.
        let Some((width, height, rgba)) = svg::draw_with_text(&bytes, limits) else {
            return Ok((image, size));
        };
        let image = self.cache.rgba(width, height, rgba);
        image.wait().map_err(ToString::to_string)?;
        Ok((image, size))
    }
}

/// Nothing is left half done under these locks, so a panic elsewhere does not matter.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
