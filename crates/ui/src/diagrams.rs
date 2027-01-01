//! The Mermaid diagrams of the shown document. A row that is built asks for its diagram here. The first time, that has
//! it drawn in the background, from its code to shapes and labels, and the row is built again when it is there.

mod engine;
mod open;
mod own;
mod picture;
mod places;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use nagira_markdown::flowchart;
use nagira_render::{Item, Role};
use rune::Waker;

use crate::worker::{Settings, Stopped, Worker};
pub(crate) use engine::{Failure, LIMITS, Look, allows, emptiness, text_font};
use engine::{check, draw};
use open::Open;
pub(crate) use open::{Owner, Room, Seen, Swap};
use own::{Own, forget_asked};
pub(crate) use picture::{Picture, scaled};
pub(crate) use places::{ArrowPlace, BoxPlace, Places, TextPlace, end_name};

#[cfg(test)]
mod tests;

/// The threads that draw. The engine needs no more than the usual stack.
const WORK: Settings = Settings {
    name: "nagira-diagrams",
    stack: 2 * 1024 * 1024,
    limit: Duration::from_secs(2),
    left_behind: 3,
};

type Drawer = Worker<Arc<str>, Look, Picture, Failure>;

fn drawer(settings: Settings, wake: Waker) -> Drawer {
    let work = |code: &Arc<str>, look: &Look| draw(code, *look);
    Worker::new(settings, wake, Box::new(work))
}

/// How much memory the drawings can take. Those of the rows in view stay, whatever they take.
const KEPT_BYTES: usize = 16 * 1024 * 1024;

/// So many diagrams are kept without a look at whether the page still has them.
const FEW: usize = 16;

/// The codes of the diagrams in `items`.
pub(crate) fn codes_of(items: &[Item]) -> impl Iterator<Item = &str> {
    items.iter().filter_map(|item| match item {
        Item::Row(row) if row.role == Role::Diagram => Some(row.text.as_str()),
        _ => None,
    })
}

/// The diagrams of the shown document, by their code.
#[derive(Default)]
pub(crate) struct Diagrams {
    /// What was asked for. Building a row, which leaves the state as it is, asks.
    entries: RefCell<HashMap<Arc<str>, Entry>>,
    /// `None` until the app has started, so nothing is drawn before there is a window.
    wake: Option<Waker>,
    /// Made by the first diagram.
    worker: OnceCell<Drawer>,
    /// Counts the changes to what the rows show. They are built again after each one.
    pub(crate) revision: u64,
    /// The revision in which the page built a row last, one with a diagram or any other.
    built: Cell<u64>,
    /// How many entries [`Self::keep`] left.
    left: usize,
    /// The last drawing of the diagram with the caret.
    open: RefCell<Option<Open>>,
    /// What draws that one.
    own: RefCell<Own>,
}

#[derive(Default)]
struct Entry {
    drawing: Drawing,
    /// The look that a drawing is asked for, until it is there.
    asked: Option<Look>,
    /// The revision in which a row asked for it last.
    used: u64,
    /// Whether only the diagram with the caret had this code.
    is_typed: bool,
}

#[derive(Default)]
enum Drawing {
    #[default]
    None,
    /// The last drawing, which can be of another look than the page has now.
    Ready(Look, Arc<Picture>),
    /// None yet. This is the last one of older code, from when the caret was on the diagram.
    Last(Arc<Picture>),
    /// It was let go to save memory, and had this size and this many lines that are not understood.
    Dropped([f32; 2], usize),
    /// It cannot be drawn, in any look.
    Failed(Failure),
}

/// What a row shows for a diagram. Edit mode never shows its code.
pub(crate) enum Shown {
    Picture(Arc<Picture>),
    /// A drawing of older code, until the one of now is there.
    Last(Arc<Picture>),
    /// Room for a drawing of this size, which is drawn again, with the number of its lines that are not understood.
    Room([f32; 2], usize),
    /// Its code, until it is drawn.
    Working,
    /// Its code, since it cannot be drawn.
    Failed(Failure),
}

impl From<Stopped> for Failure {
    fn from(stopped: Stopped) -> Self {
        match stopped {
            Stopped::TooSlow => Self::TooLarge,
            Stopped::Lost => Self::Other,
        }
    }
}

/// By hand, since a [`Waker`] has none.
impl fmt::Debug for Diagrams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Diagrams").finish_non_exhaustive()
    }
}

impl Diagrams {
    /// Starts to draw what is asked for. `wake` makes the app take what has arrived.
    pub(crate) fn start(&mut self, wake: Waker) {
        self.wake = Some(wake);
        self.revision += 1;
    }

    /// Lets go of every diagram, and of what is asked for. The worker stays, since it counts the threads left behind.
    pub(crate) fn clear(&mut self) {
        // A new map, since an emptied one keeps its memory.
        *self.entries.get_mut() = HashMap::new();
        *self.open.get_mut() = None;
        self.stop_own();
        if let Some(worker) = self.worker.get() {
            worker.stop();
        }
    }

    /// Lets go of all that is kept for code that is not among `codes`.
    pub(crate) fn keep<'a>(&mut self, codes: impl Iterator<Item = &'a str>) {
        let entries = self.entries.get_mut();
        if !entries.is_empty() {
            let codes: HashSet<&str> = codes.collect();
            entries.retain(|code, _| codes.contains(&**code));
        }
        self.left = entries.len();
        self.keep_waiting(|_| true);
    }

    /// Whether so much came since [`Self::keep`] that it is worth to look through the page for what it still has.
    pub(crate) fn has_many(&self) -> bool {
        let count = self.entries.borrow().len();
        count > FEW && count > 2 * self.left
    }

    /// The page goes. Drops what waits to be drawn. A row that still shows it asks again.
    pub(crate) fn drop_waiting(&mut self) {
        self.close_open();
        self.keep_waiting(|_| false);
    }

    /// The page builds a row. All of them say so, since those in view can be without a diagram.
    pub(crate) fn row_built(&self) {
        self.built.set(self.revision);
    }

    /// What to show for the diagram with the code `source`. Asks for its drawing if there is none in this look.
    pub(crate) fn get(&self, source: &str, look: Look) -> Shown {
        self.shown(source, look, None)
    }

    /// The same for the diagram with the caret, which a thread of its own draws.
    pub(crate) fn get_open(&self, owner: Owner, source: &str, look: Look) -> Shown {
        self.shown(source, look, Some(owner))
    }

    fn shown(&self, source: &str, look: Look, owner: Option<Owner>) -> Shown {
        let Some(wake) = &self.wake else {
            return Shown::Working;
        };
        if let Some(owner) = owner {
            self.follow_code(owner, source);
        }
        if let Err(failure) = check(source) {
            return Shown::Failed(failure);
        }
        let mut entries = self.entries.borrow_mut();
        let code = match entries.get_key_value(source) {
            Some((code, _)) => code.clone(),
            None => Arc::from(source),
        };
        let is_new = !entries.contains_key(&code);
        let entry = entries.entry(code.clone()).or_default();
        entry.used = self.revision;
        entry.is_typed = owner.is_some() && (is_new || entry.is_typed);
        let is_done = match &entry.drawing {
            Drawing::Ready(drawn, _) => *drawn == look,
            Drawing::Failed(_) => true,
            Drawing::None | Drawing::Last(_) | Drawing::Dropped(..) => false,
        };
        if is_done {
            // The page went back to this look before the other one was drawn.
            if entry.asked.take().is_some()
                && let Some(worker) = self.worker.get()
            {
                worker.keep(|job| job.key != code);
            }
        } else if entry.asked != Some(look) {
            if owner.is_some() {
                self.ask_own(wake, &mut entries, code.clone(), look);
            } else {
                self.ask(wake, code.clone(), look);
            }
        }
        let entry = entries.entry(code).or_default();
        if !is_done {
            entry.asked = Some(look);
        }
        match &entry.drawing {
            Drawing::None => Shown::Working,
            Drawing::Last(picture) => Shown::Last(picture.clone()),
            Drawing::Ready(_, picture) => Shown::Picture(picture.clone()),
            Drawing::Dropped(size, unknown) => Shown::Room(*size, *unknown),
            Drawing::Failed(failure) => Shown::Failed(failure.clone()),
        }
    }

    /// The last drawing of the diagram with the code `source`, if there is one. Asks for nothing.
    pub(crate) fn picture(&self, source: &str) -> Option<Arc<Picture>> {
        match &self.entries.borrow().get(source)?.drawing {
            Drawing::Ready(_, picture) => Some(picture.clone()),
            _ => None,
        }
    }

    /// Whether the diagram with the code `source` is known to have no drawing. Asks for nothing.
    pub(crate) fn has_failed(&self, source: &str) -> bool {
        let entries = self.entries.borrow();
        let drawing = entries.get(source).map(|entry| &entry.drawing);
        matches!(drawing, Some(Drawing::Failed(_))) || check(source).is_err()
    }

    /// The line of the diagram with the code `source` to look at: the one that cannot be read, or the first of those that are
    /// not shown, or else the first. They count from 1.
    pub(crate) fn line_of(&self, source: &str) -> usize {
        let entries = self.entries.borrow();
        if let Some(Drawing::Failed(failure)) = entries.get(source).map(|entry| &entry.drawing) {
            return failure.line();
        }
        let chart = flowchart::read(source, &LIMITS).ok();
        let unknown = chart.and_then(|chart| chart.unknown_lines().first().copied());
        unknown.map_or(1, |line| line as usize)
    }

    /// Whether a drawing is asked for that is not taken yet.
    pub(crate) fn is_asking(&self) -> bool {
        let entries = self.entries.borrow();
        entries.values().any(|entry| entry.asked.is_some())
    }

    fn ask(&self, wake: &Waker, code: Arc<str>, look: Look) {
        let worker = self.worker.get_or_init(|| drawer(WORK, wake.clone()));
        // The page has one look at a time, so the one before is not needed any more.
        worker.keep(|job| job.key != code);
        worker.ask(code, look);
    }

    /// Takes the drawings that have arrived until `now`. Returns whether the page has to be drawn again.
    pub(crate) fn take_arrived(&mut self, now: f64) -> bool {
        let entries = self.entries.get_mut();
        let mut arrived = self.own.get_mut().arrived(entries, now);
        arrived.extend(self.worker.get().into_iter().flat_map(Worker::arrived));
        let mut any = false;
        for (job, result) in arrived {
            let entry = entries.get_mut(&job.key);
            any |= entry.is_some_and(|entry| entry.take(job.look, result));
        }
        if any {
            self.trim(KEPT_BYTES);
            let oldest_in_view = self.oldest_in_view();
            self.keep_waiting(|entry| entry.used >= oldest_in_view);
            // A hidden window builds no rows. Without this, those in view would soon count as scrolled past.
            if self.built.get() == self.revision {
                self.revision += 1;
            }
        }
        any
    }

    /// The rows in view have asked in this revision or, if they are not built again yet, in the last.
    fn oldest_in_view(&self) -> u64 {
        self.revision.saturating_sub(1)
    }

    /// Drops the jobs that wait, but for those whose entry still asks for them and `is_wanted`. A dropped one can be
    /// asked for again.
    fn keep_waiting(&mut self, is_wanted: impl Fn(&Entry) -> bool) {
        let Some(worker) = self.worker.get() else {
            return;
        };
        let entries = self.entries.get_mut();
        let dropped = worker.keep(|job| {
            let entry = entries.get(&job.key);
            entry.is_some_and(|entry| entry.asked == Some(job.look) && is_wanted(entry))
        });
        forget_asked(entries, &dropped);
    }

    /// Lets go of drawings until they take at most `kept` bytes, those that no row has asked for the longest first.
    /// Those of the rows in view stay.
    fn trim(&mut self, kept: usize) {
        let oldest_in_view = self.oldest_in_view();
        let entries = self.entries.get_mut();
        let mut total: usize = entries.values().map(Entry::bytes).sum();
        let mut unused: Vec<&mut Entry> = entries
            .values_mut()
            .filter(|entry| entry.used < oldest_in_view)
            .collect();
        unused.sort_by_key(|entry| entry.used);
        for entry in unused {
            if total <= kept {
                break;
            }
            total -= entry.bytes();
            match &entry.drawing {
                Drawing::Ready(_, picture) => {
                    entry.drawing = Drawing::Dropped(picture.size, picture.unknown);
                }
                // What it did not understand can be gone from the code of now.
                Drawing::Last(picture) => entry.drawing = Drawing::Dropped(picture.size, 0),
                _ => {}
            }
        }
    }
}

#[cfg(feature = "measure")]
impl Diagrams {
    /// How many diagrams have a drawing.
    pub(crate) fn drawn(&self) -> usize {
        let entries = self.entries.borrow();
        let drawn = entries.values();
        drawn
            .filter(|entry| matches!(entry.drawing, Drawing::Ready(..)))
            .count()
    }
}

impl Entry {
    /// Takes the drawing in this look, or why there is none. Returns whether it changes anything.
    fn take(&mut self, look: Look, result: Result<Picture, Failure>) -> bool {
        self.drawing = match result {
            Ok(picture) if self.asked == Some(look) => Drawing::Ready(look, Arc::new(picture)),
            Ok(_) => return false,
            // It holds for every look.
            Err(failure) => Drawing::Failed(failure),
        };
        self.asked = None;
        true
    }

    /// How much memory its drawing stands for.
    fn bytes(&self) -> usize {
        match &self.drawing {
            Drawing::Ready(_, picture) | Drawing::Last(picture) => picture.bytes,
            _ => 0,
        }
    }
}
