//! The formulas of the shown document. A row that is built asks for its formulas here. The first time, that has them
//! drawn in the background, and the row is built again when they are there.
//!
//! A formula is near the visible part as long as a row that the page has built shows it. When the view is built, all
//! rows of the page ask, so these are the formulas that were asked for since. Those that were scrolled away since still
//! count, until the view is built again.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{fmt, mem};

use nagira_core::BlockId;
use rune::{Image, ImageCache, Waker};

use super::texts::DrawnTexts;
use super::{Look, Places, Size};
use crate::worker::{Ended, Job, Settings, Stopped, Worker};
use drawing::{Sent, draw};

mod drawing;
#[cfg(all(test, feature = "math"))]
mod tests;

/// The threads that draw. The deepest formula needs 2 MiB of stack in a debug build.
const WORK: Settings = Settings {
    left_behind: 3,
    name: "nagira-math",
    stack: 8 * MIB,
    limit: Duration::from_secs(1),
};

const MIB: usize = 1024 * 1024;

/// How much memory the pictures can take. Those near the visible part stay, whatever they take.
const KEPT_BYTES: usize = 32 * MIB;

/// How much memory the pictures near the visible part can take. The formulas beyond that show their source.
const NEAR_BYTES: usize = 128 * MIB;

/// How long after a scroll the pictures that take too much are let go, in seconds.
pub(crate) const LET_GO_AFTER: f64 = 1.0;

/// How many pixels a side a picture can have to share a texture with others, as for the images.
const SHARED_TEXTURE: u32 = 512;

/// A formula, however it is drawn.
#[derive(Clone, Eq, Hash, PartialEq)]
struct Tex {
    source: Arc<str>,
    is_display: bool,
    /// Whether the caret is to go into the drawing. It has a square in each empty box then, and the places of its parts.
    has_places: bool,
}

/// Where a formula stands. On a page, all the rest that its look depends on is the same everywhere.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Place {
    /// The size of the text around it before the zoom, as the bits of an `f32`.
    size: u32,
    is_link: bool,
    /// Whether it is in a quote and no link, which has the color of links everywhere.
    is_quoted: bool,
}

/// The text around a formula.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Around {
    /// Its size before the zoom.
    pub(crate) size: f32,
    pub(crate) is_quoted: bool,
}

/// A formula at a place of the page.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) struct Key {
    tex: Tex,
    place: Place,
}

impl Key {
    pub(crate) fn new(tex: &str, is_display: bool, around: Around, is_link: bool) -> Self {
        Self {
            tex: Tex {
                source: tex.into(),
                is_display,
                has_places: false,
            },
            place: Place {
                size: around.size.to_bits(),
                is_link,
                is_quoted: around.is_quoted && !is_link,
            },
        }
    }

    /// The same formula, drawn for the caret in it, or not.
    pub(crate) fn with_places(&self, has_places: bool) -> Self {
        let mut key = self.clone();
        key.tex.has_places = has_places;
        key
    }
}

/// A drawn formula, which Rune was given.
#[derive(Clone, Debug)]
pub(crate) struct Drawn {
    pub(crate) image: Image,
    pub(crate) size: Size,
    /// Where its parts are, if it was drawn for that and they can be told from each other.
    pub(crate) places: Option<Arc<Places>>,
    /// How much memory the picture can take, with the smaller copies that Rune makes of it.
    bytes: usize,
}

/// What a text shows for a formula.
pub(crate) enum Shown {
    /// Its picture, which can be of the size before a zoom.
    Drawn(Drawn),
    /// Its source, since it cannot be drawn.
    Failed,
    /// Its source, as long as there is no room for its picture.
    NoRoom,
    /// Its source, until it is drawn.
    Waiting,
}

/// What is known of the places in the drawing of the open formula.
pub(crate) enum OwnPlaces {
    /// It is not drawn yet.
    Waiting,
    /// It cannot be drawn, or its parts cannot be told from each other.
    Lacking,
    There {
        /// The TeX that was drawn, as the document has it.
        source: Arc<str>,
        size: Size,
        places: Arc<Places>,
    },
}

/// Why a formula has no picture. Without the words of the engine, which can quote the formula: they are the user's own
/// text, and this is written to the log.
#[derive(Clone, Copy, Debug)]
enum Failure {
    Refused,
    TooSlow,
    Lost,
}

impl From<Stopped> for Failure {
    fn from(stopped: Stopped) -> Self {
        match stopped {
            Stopped::TooSlow => Self::TooSlow,
            Stopped::Lost => Self::Lost,
        }
    }
}

type Drawer = Worker<Tex, (Place, Look), Sent, Failure>;
type Arrived = Ended<Tex, (Place, Look), Sent, Failure>;

enum Drawing {
    None,
    Ready(Look, Drawn),
    /// There was no room for the picture of this look, which takes so many bytes. With the picture before it, if that
    /// has the same color. While it is asked for again, room is kept for it.
    NoRoom(Look, usize, Option<Drawn>),
}

struct Entry {
    drawing: Drawing,
    /// The look that is asked for, until it is there.
    asked: Option<Look>,
    /// The count of `Formulas::built` when a row asked for it last.
    used: u64,
}

/// The formula that is open in Edit mode, whose TeX changes with each key.
#[derive(Default)]
struct Own {
    /// Which one it is, and what it is now.
    of: Option<(BlockId, Key)>,
    /// What it was when it had its last good drawing. That shows until there is a newer one.
    last: Option<Key>,
    /// The one that was closed last, and its drawing with places, which shows until the one without is there.
    closed: Option<(Key, Key)>,
}

/// The formulas of the shown document.
#[derive(Default)]
pub(crate) struct Formulas {
    /// What was asked for. Building a row, which leaves the state as it is, asks.
    entries: RefCell<HashMap<Key, Entry>>,
    own: Own,
    /// The formulas of the document that cannot be drawn.
    failed: HashSet<Tex>,
    /// `None` until the app has started, so nothing is drawn before there is a window.
    wake: Option<Waker>,
    /// Made by the first formula.
    worker: OnceCell<Drawer>,
    /// The drawn pictures that Rune has not taken yet. They stay here until it has, also when no row shows them:
    /// Rune keeps the pixels until then, so they have to count for the limit of what waits to be taken.
    undecoded: Vec<Arrived>,
    /// Whether the cache of Rune has woken the app since the last `take_arrived`. It does for each picture that it takes,
    /// and again when a large one is ready to be drawn.
    is_drawable: Arc<AtomicBool>,
    /// Whether a row of the page shows a large picture, which has to be drawn again when it is ready.
    has_large: Cell<bool>,
    /// Counts how often the page was built.
    built: Cell<u64>,
    /// Whether `take_arrived` has something to do when nothing has arrived.
    is_due: Cell<bool>,
    /// Whether the pictures take more than `KEPT_BYTES`.
    is_full: bool,
    /// When the page is built again because it was scrolled, on the clock of the app.
    let_go_at: Option<f64>,
    /// Whether a formula has no room. As long as it is, the page has to be built after a scroll too, which can make room.
    pub(crate) is_crowded: bool,
    /// The texts that show drawn formulas.
    pub(crate) texts: DrawnTexts,
    /// Counts the changes to what the rows show. They are built again after each one.
    pub(crate) revision: u64,
}

/// By hand, since a [`Waker`] has none.
impl fmt::Debug for Formulas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Formulas").finish_non_exhaustive()
    }
}

impl Formulas {
    /// Starts to draw what is asked for. `wake` makes the app take what has arrived. In a build without the feature
    /// `math` nothing is ever drawn.
    pub(crate) fn start(&mut self, wake: Waker) {
        if cfg!(feature = "math") {
            self.wake = Some(wake);
            self.revision += 1;
        }
    }

    /// Lets go of every formula, and of what is asked for. The worker stays, since it counts the threads left behind.
    pub(crate) fn clear(&mut self) {
        // New ones, since an emptied one keeps its memory.
        *self.entries.get_mut() = HashMap::new();
        self.failed = HashSet::new();
        self.own = Own::default();
        self.texts.clear();
        // What Rune has not taken yet still has to count, also what has arrived since the last `take_arrived`.
        drop(self.arrived());
        self.undecoded.shrink_to_fit();
        self.is_due.set(false);
        self.has_large.set(false);
        self.is_full = false;
        self.is_crowded = false;
        if let Some(worker) = self.worker.get() {
            worker.stop();
        }
    }

    /// The document was read again and has these `formulas`, each with whether it is a display formula. Forgets the
    /// failures of all others, and which texts had drawn ones.
    pub(crate) fn keep<'a>(&mut self, formulas: impl IntoIterator<Item = (&'a str, bool)>) {
        self.texts.clear();
        if self.failed.is_empty() {
            return;
        }
        let kept: HashSet<(&str, bool)> = formulas.into_iter().collect();
        self.failed
            .retain(|tex| kept.contains(&(&*tex.source, tex.is_display)));
    }

    /// Drops what waits to be drawn or for room, and takes no formula for near any more. A row that shows one asks
    /// again.
    pub(crate) fn drop_waiting(&mut self) {
        *self.built.get_mut() += 1;
        self.has_large.set(false);
        self.tidy();
    }

    /// The view calls this each time it builds the page, before the rows ask.
    pub(crate) fn page_is_built(&self) {
        self.built.set(self.built.get() + 1);
        self.has_large.set(false);
        // Only once the rows have asked is it known which formulas are left.
        if self.is_crowded || self.is_full {
            self.wake_to_tidy();
        }
    }

    /// The page was scrolled at the time `now`. What was scrolled away counts as near until the view is built again. If
    /// the pictures take too much, returns when to call [`Formulas::is_time_to_let_go`], once for many steps of a scroll.
    pub(crate) fn scrolled(&mut self, now: f64) -> Option<f64> {
        if !self.is_full || self.let_go_at.is_some() {
            return None;
        }
        self.let_go_at = Some(now + LET_GO_AFTER);
        self.let_go_at
    }

    /// Whether the view has to be built again at the time `now`, to let go of the pictures that were scrolled away.
    pub(crate) fn is_time_to_let_go(&mut self, now: f64) -> bool {
        let is_time = self.let_go_at.take_if(|at| *at <= now).is_some();
        is_time && self.is_full
    }

    /// Makes the app call [`Formulas::take_arrived`], though nothing may have arrived.
    fn wake_to_tidy(&self) {
        if let Some(wake) = &self.wake
            && !self.is_due.replace(true)
        {
            wake();
        }
    }

    /// Follows the formula that is open. Of what its TeX was on the way, only the last good drawing is kept.
    pub(crate) fn follow(&mut self, open: Option<(BlockId, Key)>) {
        if self.own.of == open {
            return;
        }
        let entries = self.entries.get_mut();
        let is_ready = |key: &Key| {
            let entry = entries.get(key);
            entry.is_some_and(|entry| matches!(entry.drawing, Drawing::Ready(..)))
        };
        let was = self.own.of.take();
        if let Some((id, key)) = &was {
            let is_closed = open.as_ref().is_none_or(|(open, _)| open != id);
            let plain = key.with_places(false);
            if is_closed && plain != *key {
                let drawn = if is_ready(key) {
                    Some(key.clone())
                } else {
                    self.own.last.take()
                };
                self.own.closed = drawn.map(|drawn| (plain, drawn));
            }
        }
        let was = was.filter(|(id, _)| open.as_ref().is_some_and(|(open, _)| open == id));
        if let Some((_, was)) = was {
            if is_ready(&was) {
                self.own.last = Some(was);
            } else {
                // Another row that shows it asks for it again.
                let is_left = entries.remove(&was).is_some();
                if self.failed.remove(&was.tex) || is_left {
                    self.revision += 1;
                    self.wake_to_tidy();
                }
            }
        } else {
            let key = open.as_ref().map(|(_, key)| key);
            // When it is opened, the drawing without places is there.
            let same = key.map(|key| [key.clone(), key.with_places(false)]);
            self.own.last = same.into_iter().flatten().find(is_ready);
        }
        self.own.of = open;
    }

    /// Whether the TeX of the open formula cannot be drawn.
    pub(crate) fn has_own_failed(&self) -> bool {
        let own = self.own.of.as_ref();
        own.is_some_and(|(_, key)| self.failed.contains(&key.tex))
    }

    /// The key of the open formula if `key` is of the same formula, which is drawn as that one then.
    fn own_of(&self, key: &Key) -> Option<&Key> {
        let (_, own) = self.own.of.as_ref()?;
        (own.with_places(false) == *key).then_some(own)
    }

    /// Where the parts of the open formula are in its drawing for the caret.
    pub(crate) fn own_places(&self) -> OwnPlaces {
        let own = self.own.of.as_ref().filter(|(_, key)| key.tex.has_places);
        let Some((_, key)) = own else {
            return OwnPlaces::Waiting;
        };
        match self.found(key) {
            Shown::Waiting => OwnPlaces::Waiting,
            Shown::Drawn(Drawn {
                size,
                places: Some(places),
                ..
            }) => OwnPlaces::There {
                source: key.tex.source.clone(),
                size,
                places,
            },
            Shown::Drawn(_) | Shown::Failed | Shown::NoRoom => OwnPlaces::Lacking,
        }
    }

    /// Whether formulas are drawn.
    pub(crate) fn has_started(&self) -> bool {
        self.wake.is_some()
    }

    /// Whether a picture that was asked for is not there yet.
    pub(crate) fn is_asking(&self) -> bool {
        let entries = self.entries.borrow();
        entries.values().any(|entry| entry.asked.is_some())
    }

    /// Whether it is still to be looked for formulas that have room by now, which are asked for again then.
    pub(crate) fn is_due(&self) -> bool {
        self.is_due.get()
    }

    /// `shown`, or for the open formula its last good drawing if there is none, which `find` finds.
    fn or_last(
        &self,
        key: &Key,
        is_own: bool,
        shown: Shown,
        find: impl FnOnce(&Key) -> Shown,
    ) -> Shown {
        let last = match &shown {
            Shown::Waiting | Shown::Failed if is_own => self.own.last.as_ref(),
            Shown::Waiting => {
                let closed = self.own.closed.as_ref();
                closed.and_then(|(own, drawn)| (own == key).then_some(drawn))
            }
            _ => None,
        };
        match last.map(find) {
            Some(Shown::Drawn(drawn)) => Shown::Drawn(drawn),
            _ => shown,
        }
    }

    /// What to show for a formula. Asks for its picture if there is none in this look.
    pub(crate) fn get(&self, key: &Key, look: Look) -> Shown {
        let own = self.own_of(key);
        let shown = self.ask(own.unwrap_or(key).clone(), look);
        // Asked for too, so that it follows the zoom and the theme.
        self.or_last(key, own.is_some(), shown, |last| {
            self.ask(last.clone(), look)
        })
    }

    fn ask(&self, key: Key, look: Look) -> Shown {
        let Some(wake) = &self.wake else {
            return Shown::Waiting;
        };
        if self.failed.contains(&key.tex) {
            return Shown::Failed;
        }
        let (tex, place) = (key.tex.clone(), key.place);
        let mut entries = self.entries.borrow_mut();
        let entry = entries.entry(key).or_insert(Entry {
            drawing: Drawing::None,
            asked: None,
            used: 0,
        });
        entry.used = self.built.get();
        if entry.asked != Some(look) {
            let is_done = entry.is_done(look);
            let old = mem::replace(&mut entry.asked, (!is_done).then_some(look));
            if !is_done {
                let worker = self.worker.get_or_init(|| self.new_worker(wake));
                worker.ask(tex, (place, look));
            }
            if old.is_some() {
                // The job for the old look is dropped with all others at once, as a page can have thousands.
                self.wake_to_tidy();
            }
        }
        let Some(drawn) = entry.shown(look) else {
            return match entry.drawing {
                Drawing::NoRoom(..) => Shown::NoRoom,
                _ => Shown::Waiting,
            };
        };
        let (width, height) = drawn.image.pixels().size();
        // Rune does not start this for an image in a line of text, whose place would stay empty.
        if width.max(height) > SHARED_TEXTURE {
            drawn.image.warm();
            self.has_large.set(true);
        }
        Shown::Drawn(drawn.clone())
    }

    /// What is there for a formula, in whatever look. Asks for nothing, and does not make it count as near.
    pub(crate) fn there(&self, key: &Key) -> Shown {
        let own = self.own_of(key);
        let shown = self.found(own.unwrap_or(key));
        self.or_last(key, own.is_some(), shown, |last| self.found(last))
    }

    fn found(&self, key: &Key) -> Shown {
        if self.failed.contains(&key.tex) {
            return Shown::Failed;
        }
        let entries = self.entries.borrow();
        match entries.get(key).map(|entry| &entry.drawing) {
            Some(Drawing::Ready(_, drawn) | Drawing::NoRoom(_, _, Some(drawn))) => {
                Shown::Drawn(drawn.clone())
            }
            Some(Drawing::NoRoom(_, _, None)) => Shown::NoRoom,
            Some(Drawing::None) | None => Shown::Waiting,
        }
    }

    fn new_worker(&self, wake: &Waker) -> Drawer {
        let cache_wake: Waker = {
            let (is_drawable, wake) = (self.is_drawable.clone(), wake.clone());
            Arc::new(move || {
                is_drawable.store(true, Ordering::SeqCst);
                wake();
            })
        };
        let (cache, untaken) = (ImageCache::new(cache_wake), Arc::default());
        let work = move |tex: &Tex, (_, look): &(Place, Look)| draw(&cache, &untaken, tex, *look);
        Worker::new(WORK, wake.clone(), Box::new(work))
    }

    /// Takes the pictures that have arrived. Returns whether the page has to be drawn again.
    pub(crate) fn take_arrived(&mut self) -> bool {
        let is_drawable = self.is_drawable.swap(false, Ordering::SeqCst) && self.has_large.get();
        let arrived = self.arrived();
        if arrived.is_empty() && !self.is_due.get() {
            return is_drawable;
        }
        let is_changed = self.take(arrived);
        self.tidy();
        if is_changed {
            self.revision += 1;
        }
        is_changed || is_drawable
    }

    /// The failures and the pictures that can be shown by now. For each of the others Rune wakes the app later.
    fn arrived(&mut self) -> Vec<Arrived> {
        let arrived = self.worker.get().map(Worker::arrived).unwrap_or_default();
        self.undecoded.extend(arrived);
        let is_ready = |(_, result): &mut Arrived| result.as_ref().map_or(true, Sent::is_ready);
        self.undecoded.extract_if(.., is_ready).collect()
    }

    /// Takes these pictures and failures. Returns whether one is for a formula near the visible part.
    fn take(&mut self, arrived: Vec<Arrived>) -> bool {
        let built = self.built.get();
        let entries = self.entries.get_mut();
        let near = entries.values().filter(|entry| entry.used == built);
        let mut near_bytes: usize = near.map(Entry::bytes).sum();
        let mut is_changed = false;
        let mut has_failed = false;
        for (job, result) in arrived {
            let sent = match result.and_then(Sent::checked) {
                Ok(sent) => sent,
                Err(failure) => {
                    // The TeX of the open formula can have changed since. Its failures would add up with each key. At
                    // another place it can still be wanted, and its job there went with this one.
                    let is_wanted = entries.contains_key(&key_of(&job))
                        || entries.keys().any(|key| key.tex == job.key);
                    if !is_wanted {
                        continue;
                    }
                    tracing::debug!("cannot draw a formula: {failure:?}");
                    self.failed.insert(job.key);
                    has_failed = true;
                    continue;
                }
            };
            let look = job.look.1;
            let entry = entries.get_mut(&key_of(&job));
            let Some(entry) = entry.filter(|entry| entry.asked == Some(look)) else {
                continue;
            };
            let is_near = entry.used == built;
            // Its own old picture does not count, since the new one takes its place.
            let others = near_bytes - if is_near { entry.bytes() } else { 0 };
            entry.accept(look, sent, NEAR_BYTES.saturating_sub(others));
            if is_near {
                near_bytes = others + entry.bytes();
                // Also without room for it: only when the page is built again is it known for sure what is near.
                is_changed = true;
            }
        }
        if has_failed {
            entries.retain(|key, entry| {
                let is_failed = self.failed.contains(&key.tex);
                is_changed |= is_failed && entry.used == built;
                !is_failed
            });
        }
        is_changed
    }

    /// Lets go of what is not needed any more, and has drawn again what there is room for by now.
    fn tidy(&mut self) {
        self.is_due.set(false);
        self.drop_unwanted();
        self.fill_room();
        self.trim();
    }

    /// Drops the jobs that wait for a look that no row shows any more, or for a formula that is not near. Such a formula
    /// goes too if it has nothing to show.
    fn drop_unwanted(&mut self) {
        let Some(worker) = self.worker.get() else {
            return;
        };
        let built = self.built.get();
        let entries = self.entries.get_mut();
        let dropped = worker.keep(|job| {
            let entry = entries.get(&key_of(job));
            entry.is_some_and(|entry| entry.used == built && entry.asked == Some(job.look.1))
        });
        for job in dropped {
            if let Some(entry) = entries.get_mut(&key_of(&job))
                && entry.asked == Some(job.look.1)
            {
                entry.asked = None;
            }
        }
        entries.retain(|_, entry| {
            let is_ready = matches!(entry.drawing, Drawing::Ready(..));
            entry.used == built || entry.asked.is_some() || is_ready
        });
    }

    /// Asks again for the formulas near the visible part that had no room and have it now.
    fn fill_room(&mut self) {
        self.is_crowded = false;
        let Some(worker) = self.worker.get() else {
            return;
        };
        let built = self.built.get();
        let entries = self.entries.get_mut();
        let is_near = |entry: &Entry| entry.used == built;
        let near = entries.values().filter(|entry| is_near(entry));
        let mut claimed: usize = near.map(Entry::claimed).sum();
        for (key, entry) in entries.iter_mut().filter(|(_, entry)| is_near(entry)) {
            let Drawing::NoRoom(look, bytes, _) = entry.drawing else {
                continue;
            };
            self.is_crowded = true;
            let others = claimed - entry.claimed();
            // What is not decoded yet can take the room on the way. Then the formula would be drawn over and over.
            let is_way_free = self.undecoded.is_empty();
            if is_way_free && entry.asked.is_none() && others + bytes <= NEAR_BYTES {
                entry.asked = Some(look);
                worker.ask(key.tex.clone(), (key.place, look));
                claimed = others + entry.claimed();
            }
        }
    }

    /// Lets go of formulas until they take at most `KEPT_BYTES`, those that no row has asked for the longest first.
    /// Those near the visible part stay.
    fn trim(&mut self) {
        let built = self.built.get();
        let entries = self.entries.get_mut();
        let bytes_of = |key: &Key, entry: &Entry| key.tex.source.len() + entry.bytes();
        let all = entries.iter().map(|(key, entry)| bytes_of(key, entry));
        let mut total: usize = all.sum();
        if total > KEPT_BYTES {
            let far = entries.iter().filter(|(_, entry)| entry.used != built);
            let mut far: Vec<(u64, Key)> =
                far.map(|(key, entry)| (entry.used, key.clone())).collect();
            far.sort_unstable_by_key(|(used, _)| *used);
            for (_, key) in far {
                if total <= KEPT_BYTES {
                    break;
                }
                if let Some(entry) = entries.remove(&key) {
                    total -= bytes_of(&key, &entry);
                }
            }
        }
        self.is_full = total > KEPT_BYTES;
    }
}

impl Entry {
    /// Whether nothing has to be drawn for this look: the picture is there, or it is known that it has no room.
    fn is_done(&self, look: Look) -> bool {
        match &self.drawing {
            Drawing::None => false,
            Drawing::Ready(drawn, _) | Drawing::NoRoom(drawn, ..) => *drawn == look,
        }
    }

    /// The picture that is shown in this look, which can be of another size. Without room for the right one, it has to
    /// have the right color: dark letters cannot be seen on a dark page.
    fn shown(&self, look: Look) -> Option<&Drawn> {
        match &self.drawing {
            Drawing::Ready(_, drawn) => Some(drawn),
            Drawing::NoRoom(wanted, _, old) if wanted.ink == look.ink => old.as_ref(),
            Drawing::None | Drawing::NoRoom(..) => None,
        }
    }

    /// Takes the picture that was asked for, if it takes at most `room` bytes.
    fn accept(&mut self, look: Look, sent: Sent, room: usize) {
        self.asked = None;
        let bytes = sent.bytes;
        self.drawing = if let Some(drawn) = sent.drawn.filter(|_| bytes <= room) {
            Drawing::Ready(look, drawn)
        } else {
            let old = match mem::replace(&mut self.drawing, Drawing::None) {
                Drawing::Ready(old_look, old) if old_look.ink == look.ink => Some(old),
                Drawing::NoRoom(old_look, _, old) if old_look.ink == look.ink => old,
                _ => None,
            };
            Drawing::NoRoom(look, bytes, old)
        };
    }

    /// How much memory its picture takes.
    fn bytes(&self) -> usize {
        match &self.drawing {
            Drawing::Ready(_, drawn) | Drawing::NoRoom(_, _, Some(drawn)) => drawn.bytes,
            Drawing::None | Drawing::NoRoom(_, _, None) => 0,
        }
    }

    /// How much memory its picture takes, or the one that is drawn again because there is room for it.
    fn claimed(&self) -> usize {
        match &self.drawing {
            Drawing::NoRoom(look, bytes, _) if self.asked == Some(*look) => {
                self.bytes().max(*bytes)
            }
            _ => self.bytes(),
        }
    }
}

fn key_of(job: &Job<Tex, (Place, Look)>) -> Key {
    Key {
        tex: job.key.clone(),
        place: job.look.0,
    }
}
