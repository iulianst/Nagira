//! Works on what the page needs in the background, and gives up what takes too long.
//!
//! `K` is what is worked on, `L` how it should look, `T` what comes of it and `E` why nothing does. A thread, the
//! watcher, hands the jobs to another that works, and waits for each only so long. Work cannot be stopped, so the
//! thread of a job that is given up is left behind, and ends when it is done. Without jobs no thread runs, unless the
//! worker is told to hold them.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;
use std::{io, mem, thread};

use rune::Waker;

#[cfg(test)]
mod tests;

/// Does a job. Not a `fn`, so that the one of a test can hold its signals.
pub(crate) type Work<K, L, T, E> = dyn Fn(&K, &L) -> Result<T, E> + Send + Sync;

/// A job and what came of it.
pub(crate) type Ended<K, L, T, E> = (Job<K, L>, Result<T, E>);

#[derive(Clone)]
pub(crate) struct Job<K, L> {
    pub(crate) key: K,
    pub(crate) look: L,
    stops: u64,
}

/// Why a job has no result of its own.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stopped {
    /// It took longer than the limit.
    TooSlow,
    /// Its thread ended or never began.
    Lost,
}

#[derive(Clone, Copy)]
pub(crate) struct Settings {
    /// The name of the watcher. The threads that work have it with `-work` behind it.
    pub(crate) name: &'static str,
    /// The stack of a thread that works, in bytes.
    pub(crate) stack: usize,
    /// How long a job may take.
    pub(crate) limit: Duration,
    /// How many threads can work at a time, those left behind included. With so many, the next job waits.
    pub(crate) left_behind: usize,
}

/// Works on jobs, the latest first. Not `Clone`: when it is dropped, what waits goes.
pub(crate) struct Worker<K, L, T, E>(Arc<Shared<K, L, T, E>>);

struct Shared<K, L, T, E> {
    queue: Mutex<Queue<K, L>>,
    /// Told when a thread ends, when jobs are dropped or come to a thread that is held, and when none is held any more.
    changed: Condvar,
    /// Never locked together with the queue.
    ended: Mutex<Vec<Ended<K, L, T, E>>>,
    wake: Waker,
    work: Box<Work<K, L, T, E>>,
    settings: Settings,
}

struct Queue<K, L> {
    /// The latest last. That goes first.
    jobs: Vec<Job<K, L>>,
    /// Counts the stops. A job from before the last one is not wanted.
    stops: u64,
    is_watched: bool,
    /// Whether the threads stay without a job.
    is_held: bool,
    /// The threads that work, those left behind included.
    engines: usize,
    /// Whether the watcher waits for one of them to end.
    #[cfg(test)]
    is_held_up: bool,
}

impl<K, L, T, E> Worker<K, L, T, E>
where
    K: Clone + PartialEq + Send + 'static,
    L: Clone + PartialEq + Send + 'static,
    T: Send + 'static,
    E: From<Stopped> + Send + 'static,
{
    /// A worker without a thread. The first job starts one.
    pub(crate) fn new(settings: Settings, wake: Waker, work: Box<Work<K, L, T, E>>) -> Self {
        let queue = Queue {
            jobs: Vec::new(),
            stops: 0,
            is_watched: false,
            is_held: false,
            engines: 0,
            #[cfg(test)]
            is_held_up: false,
        };
        Self(Arc::new(Shared {
            queue: Mutex::new(queue),
            changed: Condvar::new(),
            ended: Mutex::default(),
            wake,
            work,
            settings,
        }))
    }

    /// Asks for `key` in this look, and starts the watcher if it does not run. A job that waits for the same goes when
    /// one of them is taken, and not here: a page can ask for thousands at once.
    pub(crate) fn ask(&self, key: K, look: L) {
        let mut queue = lock(&self.0.queue);
        let stops = queue.stops;
        queue.jobs.push(Job { key, look, stops });
        let is_watched = mem::replace(&mut queue.is_watched, true);
        drop(queue);
        if is_watched {
            self.0.changed.notify_all();
        } else {
            self.start_watcher();
        }
    }

    /// Drops the jobs that wait and are not wanted any more, and returns them.
    pub(crate) fn keep(&self, is_wanted: impl Fn(&Job<K, L>) -> bool) -> Vec<Job<K, L>> {
        let dropped = lock(&self.0.queue)
            .jobs
            .extract_if(.., |job| !is_wanted(job))
            .collect();
        self.0.changed.notify_all();
        dropped
    }

    /// Has the threads stay without a job, so that the next one does not start them, or lets them go.
    pub(crate) fn hold(&self, is_held: bool) {
        lock(&self.0.queue).is_held = is_held;
        self.0.changed.notify_all();
    }

    /// Takes what has ended since the last time and is still wanted.
    pub(crate) fn arrived(&self) -> Vec<Ended<K, L, T, E>> {
        let mut ended = mem::take(&mut *lock(&self.0.ended));
        let stops = lock(&self.0.queue).stops;
        ended.retain(|(job, _)| job.stops == stops);
        ended
    }

    fn start_watcher(&self) {
        let shared = self.0.clone();
        let name = shared.settings.name;
        let thread = thread::Builder::new().name(name.to_owned());
        if let Err(err) = thread.spawn(move || shared.watch()) {
            tracing::warn!("cannot start the thread {name}: {err}");
            let mut queue = lock(&self.0.queue);
            queue.is_watched = false;
            let job = queue.jobs.pop();
            drop(queue);
            if let Some(job) = job {
                self.0.end(job, Err(Stopped::Lost.into()));
            }
        }
    }
}

/// Without bounds, since `Drop` calls it and cannot have any that the struct does not have.
impl<K, L, T, E> Worker<K, L, T, E> {
    /// Makes all that was asked for so far not wanted, and holds no thread any more.
    pub(crate) fn stop(&self) {
        let mut queue = lock(&self.0.queue);
        queue.jobs.clear();
        queue.stops += 1;
        queue.is_held = false;
        self.0.changed.notify_all();
    }
}

impl<K, L, T, E> Drop for Worker<K, L, T, E> {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
impl<K, L, T, E> Worker<K, L, T, E> {
    /// Waits until no thread is left.
    pub(crate) fn wait_until_idle(&self) {
        self.wait_until(|queue| !queue.is_watched && queue.engines == 0);
    }

    /// Waits until a job waits for a thread that is left behind.
    pub(crate) fn wait_until_held_up(&self) {
        self.wait_until(|queue| queue.is_held_up);
    }

    /// How many jobs wait.
    pub(crate) fn waiting(&self) -> usize {
        lock(&self.0.queue).jobs.len()
    }

    fn wait_until(&self, is_done: impl Fn(&Queue<K, L>) -> bool) {
        let queue = lock(&self.0.queue);
        let most = Duration::from_secs(20);
        let wait = self
            .0
            .changed
            .wait_timeout_while(queue, most, |queue| !is_done(queue));
        let (_queue, wait) = wait.unwrap_or_else(PoisonError::into_inner);
        assert!(!wait.timed_out(), "the threads do not get there");
    }
}

impl<K, L, T, E> Shared<K, L, T, E>
where
    K: Clone + PartialEq + Send + 'static,
    L: Clone + PartialEq + Send + 'static,
    T: Send + 'static,
    E: From<Stopped> + Send + 'static,
{
    /// Has the jobs done one after the other, until none waits.
    fn watch(self: Arc<Self>) {
        let mut engine = None;
        while let Some(job) = self.next(engine.is_some()) {
            let result = self.run(&mut engine, &job);
            if result.is_err() {
                // What was slow or broken in one look is so in all of them.
                lock(&self.queue)
                    .jobs
                    .retain(|other| other.key != job.key || other.stops != job.stops);
            }
            self.end(job, result);
        }
    }

    /// Takes the next job, and room for an engine if there is none. `None` ends the watcher.
    fn next(&self, has_engine: bool) -> Option<Job<K, L>> {
        let has_to_wait = |queue: &mut Queue<K, L>| {
            let has_no_room = !has_engine && queue.engines == self.settings.left_behind;
            let is_held_up = has_no_room && !queue.jobs.is_empty();
            #[cfg(test)]
            {
                queue.is_held_up = is_held_up;
                self.changed.notify_all();
            }
            is_held_up || queue.is_held && queue.jobs.is_empty()
        };
        let wait = self.changed.wait_while(lock(&self.queue), has_to_wait);
        let mut queue = wait.unwrap_or_else(PoisonError::into_inner);
        let Some(job) = queue.jobs.pop() else {
            queue.is_watched = false;
            self.changed.notify_all();
            return None;
        };
        queue
            .jobs
            .retain(|other| other.key != job.key || other.look != job.look);
        if !has_engine {
            queue.engines += 1;
        }
        Some(job)
    }

    /// Has `engine` do `job`, and drops it if it did not in time. Not under the lock of the queue, which the end of an
    /// engine takes.
    fn run(
        self: &Arc<Self>,
        engine: &mut Option<Engine<K, L, T, E>>,
        job: &Job<K, L>,
    ) -> Result<T, E> {
        let working = match engine.take() {
            Some(engine) => Ok(engine),
            None => Engine::start(self),
        };
        let working = working.map_err(|err| {
            tracing::warn!("cannot start a thread of {}: {err}", self.settings.name);
            Stopped::Lost
        })?;
        let result = working.work(job, self.settings.limit)?;
        *engine = Some(working);
        result
    }

    fn end(&self, job: Job<K, L>, result: Result<T, E>) {
        lock(&self.ended).push((job, result));
        (self.wake)();
    }
}

/// The thread that works, as the watcher holds it. When this is dropped, the thread ends after the job it is at.
struct Engine<K, L, T, E> {
    jobs: mpsc::Sender<Job<K, L>>,
    done: mpsc::Receiver<Result<T, E>>,
}

impl<K, L, T, E> Engine<K, L, T, E>
where
    K: Clone + Send + 'static,
    L: Clone + Send + 'static,
    T: Send + 'static,
    E: Send + 'static,
{
    /// Starts the thread, which is counted already.
    fn start(shared: &Arc<Shared<K, L, T, E>>) -> io::Result<Self> {
        let (jobs, next) = mpsc::channel::<Job<K, L>>();
        let (results, done) = mpsc::channel();
        // Made here, so that it counts down when the thread cannot be started too.
        let counted = Counted(shared.clone());
        let work = move || {
            let shared = &counted.0;
            for job in next {
                if results.send((shared.work)(&job.key, &job.look)).is_err() {
                    break;
                }
            }
        };
        thread::Builder::new()
            .name(format!("{}-work", shared.settings.name))
            .stack_size(shared.settings.stack)
            .spawn(work)?;
        Ok(Self { jobs, done })
    }

    fn work(&self, job: &Job<K, L>, limit: Duration) -> Result<Result<T, E>, Stopped> {
        self.jobs.send(job.clone()).map_err(|_| Stopped::Lost)?;
        self.done.recv_timeout(limit).map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => Stopped::TooSlow,
            mpsc::RecvTimeoutError::Disconnected => Stopped::Lost,
        })
    }
}

/// Counts a thread that works, until it is dropped with it.
struct Counted<K, L, T, E>(Arc<Shared<K, L, T, E>>);

impl<K, L, T, E> Drop for Counted<K, L, T, E> {
    fn drop(&mut self) {
        lock(&self.0.queue).engines -= 1;
        self.0.changed.notify_all();
    }
}

/// Nothing is left half done under these locks, so a panic elsewhere does not matter.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
