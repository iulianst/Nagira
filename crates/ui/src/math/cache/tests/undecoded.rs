//! Pictures that Rune cannot take yet, since the images of the document keep its decoders busy.

use std::sync::MutexGuard;
use std::thread;

use super::*;

/// How many images Rune decodes at a time, on a computer with as many cores.
const DECODERS: usize = 4;

/// Each test needs all decoders.
static DECODERS_IN_USE: Mutex<()> = Mutex::new(());

/// Images that keep all decoders of Rune busy until this is dropped.
struct Busy {
    _gate: mpsc::Sender<()>,
    /// An image that is dropped is not decoded.
    _images: Vec<Image>,
    cache: ImageCache,
    _in_use: MutexGuard<'static, ()>,
}

impl Busy {
    fn new() -> Self {
        let in_use = DECODERS_IN_USE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (busy, is_busy) = mpsc::channel();
        let (gate, opened) = mpsc::channel::<()>();
        let opened = Mutex::new(opened);
        // A decoder that has decoded an image wakes the app itself, and does nothing else until that is done.
        let cache = ImageCache::new(Arc::new(move || {
            let _ = busy.send(());
            let _ = opened.lock().unwrap_or_else(PoisonError::into_inner).recv();
        }));
        let images = (1..=DECODERS).map(|index| picture(&cache, index as u8));
        let images = images.collect();
        let cores = thread::available_parallelism().map_or(1, usize::from);
        for _ in 0..DECODERS.min(cores) {
            is_busy.recv_timeout(LONG).expect("a decoder gets busy");
        }
        Self {
            _gate: gate,
            _images: images,
            cache,
            _in_use: in_use,
        }
    }

    /// A trial whose pictures wait for a decoder, and the image that they all have.
    fn trial(&self) -> (Trial, Image) {
        let image = picture(&self.cache, 0);
        (trial_with(image.clone()), image)
    }
}

/// An image that is just too large for Rune to take it without a decoder.
fn picture(cache: &ImageCache, gray: u8) -> Image {
    cache.rgba(65, 65, vec![gray; 65 * 65 * 4])
}

#[test]
fn the_images_of_the_document_take_no_time_from_a_formula() {
    let busy = Busy::new();
    let (wake, wakes) = waker();
    let mut formulas = Formulas::default();
    formulas.start(wake);
    let look = Look::new(100.0, Color::srgb_u8(0, 0, 0));
    let get = |formulas: &Formulas| {
        formulas.page_is_built();
        formulas.get(&key("x+y+z"), look)
    };
    assert!(matches!(get(&formulas), Shown::Waiting));
    wakes.recv_timeout(LONG).expect("the formula is drawn");
    let is_changed = formulas.take_arrived();
    assert!(!matches!(get(&formulas), Shown::Failed), "it was fast");
    assert!(!is_changed && matches!(get(&formulas), Shown::Waiting));
    // No thread waits for Rune, and nothing runs until it wakes the app.
    formulas.worker.get().expect("a worker").wait_until_idle();
    assert!(wakes.try_recv().is_err());

    drop(busy);
    while !matches!(get(&formulas), Shown::Drawn(_)) {
        wakes.recv_timeout(LONG).expect("Rune takes the picture");
        formulas.take_arrived();
    }
}

#[test]
fn pictures_that_wait_for_a_decoder_have_a_limit() {
    let busy = Busy::new();
    let (mut t, image) = busy.trial();
    let page = [("a", 60), ("b", 60), ("c", 60)];
    t.page(&page);
    let mut last = String::new();
    for _ in 0..3 {
        last = t.begins().0;
        t.ends();
    }
    // There was no room for the last one. It is not drawn over and over until there is.
    assert!(t.formulas.take_arrived());
    for _ in 0..3 {
        assert_eq!(t.page(&page), [None; 3]);
        assert!(!t.formulas.take_arrived());
    }
    assert!(t.formulas.is_crowded);
    assert_eq!(t.untaken.load(Ordering::SeqCst), 120 * MIB);
    t.nothing_else_begins();

    drop(busy);
    image.wait().expect("Rune takes the picture");
    assert!(t.formulas.take_arrived());
    assert_eq!(t.untaken.load(Ordering::SeqCst), 0);
    assert_eq!(t.kept(), 120);
    let page = [(&*last, 60)];
    assert_eq!(t.settle(&page), 1);
    assert_eq!(t.page(&page), [Some(60)]);
}

#[test]
fn a_picture_that_was_scrolled_past_builds_nothing_when_it_is_decoded() {
    let busy = Busy::new();
    let (mut t, image) = busy.trial();
    t.page(&[("a", 1)]);
    assert!(!t.next());
    t.page(&[]);
    drop(busy);
    image.wait().expect("Rune takes the picture");
    let revision = t.formulas.revision;
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.formulas.revision, revision);
    assert_eq!(t.page(&[("a", 1)]), [Some(1)]);
}

#[test]
fn a_picture_of_a_closed_document_counts_until_it_is_decoded() {
    let busy = Busy::new();
    let (mut t, image) = busy.trial();
    t.page(&[("a", 60)]);
    assert!(!t.next());
    t.formulas.clear();
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.untaken.load(Ordering::SeqCst), 60 * MIB);
    drop(busy);
    image.wait().expect("Rune takes the picture");
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.untaken.load(Ordering::SeqCst), 0);
    assert!(t.formulas.entries.borrow().is_empty());
}

#[test]
fn a_picture_that_arrives_as_its_document_is_closed_counts_too() {
    let busy = Busy::new();
    let (mut t, image) = busy.trial();
    t.page(&[("a", 60), (BROKEN, 1)]);
    t.ends();
    t.ends();
    t.formulas.clear();
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.untaken.load(Ordering::SeqCst), 60 * MIB);
    drop(busy);
    image.wait().expect("Rune takes the picture");
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.untaken.load(Ordering::SeqCst), 0);
    assert!(t.formulas.entries.borrow().is_empty());
    assert!(t.formulas.failed.is_empty());
}
