//! What the user asked for last and has not got yet, in one record. Each answer of the file worker and to a question is
//! checked against it, and one that does not belong to it changes nothing.
//!
//! A leave that has to ask about unsaved edits is in the question, and nowhere else, until that is answered. The table
//! in `docs/plans/2026-12-26-links.md` says what each event does.

use std::path::{Path, PathBuf};

use crate::dialog::Next;

/// The record. It has at most one file, one leave of the shown document and one reading.
#[derive(Debug, Default)]
pub(crate) struct Request {
    /// How many jobs were given a number.
    jobs: u64,
    /// The file to show, until it is being read.
    file: Option<File>,
    /// Closing the shown file or quitting, while it waits. It was asked for after the file, and goes first.
    leave: Option<Next>,
    /// What the worker is reading.
    reading: Option<Reading>,
    /// Whether the app has quit, which a test cannot see otherwise.
    #[cfg(test)]
    pub(crate) has_quit: bool,
}

/// A file to show that is not being read yet.
#[derive(Debug)]
enum File {
    /// The worker looks for its one name.
    LookedUp {
        number: u64,
        /// The files that were closed meanwhile. If it is one of them, it does not come back.
        closed: Vec<PathBuf>,
    },
    /// It waits until the unsaved edits are written, a question is answered or the shown file was read again.
    Known(Next),
}

/// A document that the worker is reading.
#[derive(Debug)]
pub(crate) struct Reading {
    number: u64,
    /// The file to show, or `None` for the shown file, which is read again.
    pub(crate) next: Option<Next>,
    /// The revision of the text whose edits the user let go for it.
    pub(crate) let_go: Option<u64>,
    /// Whether it is only to be shown because nothing else is.
    pub(crate) is_stand_in: bool,
}

impl Request {
    /// A number for a job, to know its answer by.
    pub(crate) fn next_number(&mut self) -> u64 {
        self.jobs += 1;
        self.jobs
    }

    /// Drops all that waits for something else than a question. The shown file is still read again.
    pub(crate) fn supersede(&mut self) {
        self.file = None;
        self.leave = None;
        self.reading = self.reading.take().filter(|reading| reading.next.is_none());
    }

    /// Notes that the worker looks for the name of a file to show. Returns the number of that job.
    pub(crate) fn look_up(&mut self) -> u64 {
        let number = self.next_number();
        let closed = Vec::new();
        self.file = Some(File::LookedUp { number, closed });
        number
    }

    /// Whether the job `number` has found the file to show, which is at `path`, if that has not been closed meanwhile.
    pub(crate) fn is_found(&mut self, number: u64, path: Option<&Path>) -> bool {
        let is_it =
            |file: &mut File| matches!(file, File::LookedUp { number: own, .. } if *own == number);
        match self.file.take_if(is_it) {
            Some(File::LookedUp { closed, .. }) => {
                !path.is_some_and(|path| closed.iter().any(|closed| closed == path))
            }
            _ => false,
        }
    }

    /// Has `next` wait, in place of what waited there.
    pub(crate) fn put(&mut self, next: Next) {
        if next.file().is_some() {
            self.file = Some(File::Known(next));
        } else {
            self.leave = Some(next);
        }
    }

    /// Takes what waits and comes first.
    pub(crate) fn take_waiting(&mut self) -> Option<Next> {
        if self.leave.is_some() {
            return self.leave.take();
        }
        let is_known = |file: &mut File| matches!(file, File::Known(_));
        match self.file.take_if(is_known)? {
            File::Known(next) => Some(next),
            File::LookedUp { .. } => None,
        }
    }

    /// Whether something waits that is not looked for.
    pub(crate) fn is_waiting(&self) -> bool {
        self.leave.is_some() || matches!(self.file, Some(File::Known(_)))
    }

    /// The leave that waits.
    pub(crate) fn leave(&self) -> Option<&Next> {
        self.leave.as_ref()
    }

    /// Drops the leave that waits. A question takes its place.
    pub(crate) fn drop_leave(&mut self) {
        self.leave = None;
    }

    /// Notes that the worker reads the file of `next`, or the shown one again for `None`. A file that was being read
    /// waits for that. Returns the number of the job.
    pub(crate) fn read(&mut self, next: Option<Next>, let_go: Option<u64>) -> u64 {
        let number = self.next_number();
        let earlier = self.reading.replace(Reading {
            number,
            next,
            let_go,
            is_stand_in: false,
        });
        if self.is_reading_again()
            && let Some(earlier) = earlier.and_then(|earlier| earlier.next)
        {
            self.put(earlier);
        }
        number
    }

    /// Notes that the worker reads the file of `next`, which the user did not ask for, since nothing is shown. Returns the
    /// number of the job.
    pub(crate) fn read_stand_in(&mut self, next: Next) -> u64 {
        let number = self.read(Some(next), None);
        if let Some(reading) = &mut self.reading {
            reading.is_stand_in = true;
        }
        number
    }

    /// Whether the job `number` reads what is waited for.
    pub(crate) fn is_reading(&self, number: u64) -> bool {
        let is_it = |reading: &Reading| reading.number == number;
        self.reading.as_ref().is_some_and(is_it)
    }

    /// Takes the reading that the job `number` was for.
    pub(crate) fn take_reading(&mut self, number: u64) -> Option<Reading> {
        self.reading.take_if(|reading| reading.number == number)
    }

    /// Whether the shown file is being read again.
    pub(crate) fn is_reading_again(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|reading| reading.next.is_none())
    }

    /// Takes the reading of the shown file again.
    pub(crate) fn take_reading_again(&mut self) -> Option<Reading> {
        self.reading.take_if(|reading| reading.next.is_none())
    }

    /// Takes back that edits may go. A file that is being read asks about them when it arrives, and the shown one is not
    /// read again.
    pub(crate) fn keep_edits(&mut self) {
        self.take_reading_again();
        self.end_permission();
    }

    /// Takes back that edits may go, since the document that had them is replaced.
    pub(crate) fn end_permission(&mut self) {
        if let Some(reading) = &mut self.reading {
            reading.let_go = None;
        }
    }

    /// Takes back that edits may go for another file, since the shown one is found to have no text any more: the user let
    /// them go while it had one. The answer to read it again stands.
    pub(crate) fn keep_only_copy(&mut self) {
        if !self.is_reading_again() {
            self.end_permission();
        }
    }

    /// Whether a file is on its way, also one that is still looked up.
    pub(crate) fn awaits_file(&self) -> bool {
        self.file.is_some() || self.reading.is_some()
    }

    /// Whether it is known which file comes next.
    pub(crate) fn has_file(&self) -> bool {
        self.reading.is_some() || matches!(self.file, Some(File::Known(_)))
    }

    /// Drops the file at `closed`, which was closed: it does not come back.
    pub(crate) fn forget(&mut self, closed: &Path) {
        let is_other = |next: &Next| next.file() != Some(closed);
        match &mut self.file {
            Some(File::LookedUp { closed: all, .. }) => all.push(closed.to_owned()),
            Some(File::Known(next)) if !is_other(next) => self.file = None,
            _ => {}
        }
        self.reading = self
            .reading
            .take()
            .filter(|reading| reading.next.as_ref().is_none_or(is_other));
    }

    /// Whether nothing is asked for that is not done.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.file.is_none() && self.leave.is_none() && self.reading.is_none()
    }
}
