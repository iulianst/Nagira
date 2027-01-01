//! Draws the diagram with the caret with a thread of its own, so that no other diagram holds it up. The thread stays while
//! the caret does. Only the last code waits for it, and codes typed on the way are not kept.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use rune::Waker;

use super::open::{Owner, has_no_box};
use super::{Diagrams, Drawer, Drawing, Entry, Failure, Look, Picture, WORK, drawer};
use crate::worker::{Ended, Job, Settings};

/// While a slow drawing has the one thread, the next one waits.
pub(super) const OWN_WORK: Settings = Settings {
    name: "nagira-diagram",
    left_behind: 1,
    ..WORK
};

/// How long nothing is typed before a very large drawing shows, in seconds.
const PAUSE: f64 = 0.3;

type Drawn = Ended<Arc<str>, Look, Picture, Failure>;
type Entries = HashMap<Arc<str>, Entry>;

#[derive(Default)]
pub(super) struct Own {
    /// Made when the diagram with the caret is asked for the first time.
    pub(super) worker: OnceCell<Drawer>,
    owner: Option<Owner>,
    /// The code that the diagram has now.
    code: Option<Arc<str>>,
    /// The codes of this diagram that are asked for and not there yet. What the one before asked for can still come too.
    asked: Vec<Arc<str>>,
    /// The code that the last letter gave, and when it was typed.
    typed: Option<(String, f64)>,
    /// A drawing that came, and waits until nothing is typed.
    late: Option<(Job<Arc<str>, Look>, Picture)>,
    /// The code of the drawing that came last, until the page shows it.
    latest: Option<Arc<str>>,
}

impl Own {
    /// Draws `code`, and nothing else that waits.
    fn ask(&mut self, wake: &Waker, entries: &mut Entries, code: Arc<str>, look: Look) {
        let worker = self.worker.get_or_init(|| drawer(OWN_WORK, wake.clone()));
        let dropped = worker.keep(|_| false);
        forget_asked(entries, &dropped);
        worker.ask(code.clone(), look);
        worker.hold(true);
        self.asked
            .retain(|other| dropped.iter().all(|job| job.key != *other));
        self.asked.push(code);
    }

    /// Takes what has arrived. Of several drawings only that of the code of now counts, or else the last one. A
    /// very large one waits while one types.
    pub(super) fn arrived(&mut self, entries: &mut Entries, now: f64) -> Vec<Drawn> {
        let Some(worker) = self.worker.get() else {
            return Vec::new();
        };
        let mut taken = Vec::new();
        for (job, result) in worker.arrived() {
            let at = self.asked.iter().position(|code| *code == job.key);
            let is_own = at.map(|at| self.asked.remove(at)).is_some();
            match result {
                Ok(picture) if is_own => {
                    // The one of the code of now stays, when an edit went back to that before the other one was drawn.
                    let is_now = |key: &Arc<str>| Some(key) == self.code.as_ref();
                    let late = self.late.as_ref();
                    let is_passed =
                        late.is_some_and(|(last, _)| is_now(&last.key)) && !is_now(&job.key);
                    let passed = if is_passed {
                        Some(job)
                    } else {
                        // The same can be asked for twice. Then the entry still asks for it.
                        let own = (job.key.clone(), job.look);
                        let last = self.late.replace((job, picture)).map(|(job, _)| job);
                        last.filter(|last| (&last.key, last.look) != (&own.0, own.1))
                    };
                    forget_asked(entries, passed.as_slice());
                }
                _ => taken.push((job, result)),
            }
        }
        if self.pause_left(now).is_none()
            && let Some((job, picture)) = self.late.take()
        {
            self.latest = Some(job.key.clone());
            taken.push((job, Ok(picture)));
        }
        taken
    }

    /// How long the drawing that waits has to wait still, in seconds.
    fn pause_left(&self, now: f64) -> Option<f64> {
        let (_, picture) = self.late.as_ref()?;
        let (_, at) = self.typed.as_ref().filter(|_| picture.is_very_large())?;
        let left = at + PAUSE - now;
        (left > 0.0).then_some(left)
    }
}

impl Diagrams {
    /// The row of the diagram with the caret is built, which has this code now. What another action than typing gave does
    /// not wait for a pause.
    pub(super) fn follow_code(&self, owner: Owner, code: &str) {
        self.leave_open(owner);
        let mut own = self.own.borrow_mut();
        own.owner = Some(owner);
        if own.code.as_deref() == Some(code) {
            return;
        }
        own.code = Some(Arc::from(code));
        own.typed.take_if(|(typed, _)| typed != code);
        let open = self.open.borrow();
        let seen = open.as_ref().map(|open| &open.code);
        let is_passed = |other: &Arc<str>, entry: &Entry| {
            let is_seen = Some(other) == seen || Some(other) == own.latest.as_ref();
            entry.is_typed && entry.asked.is_none() && **other != *code && !is_seen
        };
        let mut entries = self.entries.borrow_mut();
        entries.retain(|other, entry| !is_passed(other, entry));
    }

    /// Asks the thread of its own for the diagram with the caret.
    pub(super) fn ask_own(&self, wake: &Waker, entries: &mut Entries, code: Arc<str>, look: Look) {
        self.own.borrow_mut().ask(wake, entries, code, look);
    }

    /// A letter was typed at the time `now`, which gave the diagram with the caret this code.
    pub(crate) fn typed(&mut self, code: String, now: f64) {
        self.own.get_mut().typed = Some((code, now));
    }

    /// How long a drawing that waits for a pause has to wait still, in seconds.
    pub(crate) fn pause_left(&self, now: f64) -> Option<f64> {
        self.own.borrow().pause_left(now)
    }

    /// The code of the drawing that came last, if the page did not show it yet.
    pub(super) fn take_latest(&self) -> Option<Arc<str>> {
        self.own.borrow_mut().latest.take()
    }

    /// The caret is where `owner` says now. Lets go of the last drawing of a diagram that it was on before, and of the
    /// thread for that.
    pub(crate) fn leave_open(&self, owner: Owner) {
        let is_other = |own: Option<Owner>| own.is_some_and(|own| own != owner);
        let open = self.open.borrow().as_ref().map(|open| open.owner);
        if is_other(open) || is_other(self.own.borrow().owner) {
            self.close_open();
        }
    }

    /// The caret is on no diagram any more. If the one that it was on is still to be drawn, its last drawing stays until
    /// then.
    pub(super) fn close_open(&self) {
        let open = self.open.take();
        let mut own = self.own.borrow_mut();
        let worker = mem::take(&mut own.worker);
        let last = mem::replace(
            &mut *own,
            Own {
                worker,
                ..Own::default()
            },
        );
        let mut entries = self.entries.borrow_mut();
        if let Some(worker) = own.worker.get() {
            worker.hold(false);
            // The row asks the other threads for it.
            forget_asked(&mut entries, &worker.keep(|_| false));
        }
        if let Some((job, picture)) = last.late
            && let Some(entry) = entries.get_mut(&job.key)
        {
            entry.take(job.look, Ok(picture));
        }
        let code = last.code.filter(|code| !has_no_box(code));
        let entry = code.and_then(|code| entries.get_mut(&code));
        if let Some((entry, open)) = entry.zip(open)
            && matches!(entry.drawing, Drawing::None)
        {
            entry.drawing = Drawing::Last(open.picture);
        }
    }

    /// Nothing that the thread of its own was asked for is wanted any more.
    pub(super) fn stop_own(&mut self) {
        let own = self.own.get_mut();
        let worker = mem::take(&mut own.worker);
        if let Some(worker) = worker.get() {
            worker.stop();
        }
        *own = Own {
            worker,
            ..Own::default()
        };
    }
}

/// These jobs are not done. What still needs one asks again.
pub(super) fn forget_asked(entries: &mut Entries, jobs: &[Job<Arc<str>, Look>]) {
    for job in jobs {
        if let Some(entry) = entries.get_mut(&job.key) {
            entry.asked.take_if(|look| *look == job.look);
        }
    }
}
