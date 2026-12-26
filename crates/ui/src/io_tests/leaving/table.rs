//! The table "What was asked for last" of `docs/plans/2026-12-26-links.md` as plain code, with files that are numbers.

mod follow;

use std::collections::VecDeque;

/// What a file has.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Disk {
    Text(String),
    /// Bytes that are no text.
    Garbled(Vec<u8>),
    Gone,
}

/// What comes once the edits are answered for or written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Next {
    Show { file: usize, by_link: bool },
    Close(usize),
    Quit,
}

/// The question on the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Question {
    Unsaved(Next),
    Changed {
        next: Option<Next>,
        /// What the file had when the question came.
        version: Disk,
        /// The user was told of another version before.
        is_again: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Reply {
    Save,
    Discard,
    Overwrite,
    Reload,
    Cancel,
}

/// Why a file was not opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Failure {
    file: usize,
    is_gone: bool,
    /// A link to a file that is gone has a message of its own.
    by_link: bool,
}

/// The document on the page.
#[derive(Debug)]
pub(super) struct Page {
    pub(super) file: usize,
    /// Every text it had, for undo.
    texts: Vec<String>,
    at: usize,
    /// How often the text changed.
    changes: usize,
    saved: String,
    /// The file has something else than `saved`.
    is_other: bool,
    /// What the user was told last that the file has in place of `saved`, and whether that was during the save that is
    /// under way.
    told: Option<(Disk, bool)>,
    saving: Option<(usize, String)>,
    /// Another save was asked for, with this text.
    again: Option<String>,
}

impl Page {
    fn new(file: usize, text: String) -> Self {
        Self {
            file,
            texts: vec![text.clone()],
            at: 0,
            changes: 0,
            saved: text,
            is_other: false,
            told: None,
            saving: None,
            again: None,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.texts[self.at]
    }

    pub(super) fn is_edited(&self) -> bool {
        let is_other = |(_, text): &(usize, String)| text != self.text();
        self.is_other || self.saved != self.text() || self.saving.as_ref().is_some_and(is_other)
    }

    /// Whether a file with `text` has what the document last saw there or is writing.
    fn holds(&self, text: &str) -> bool {
        self.saved == text
            || self
                .saving
                .as_ref()
                .is_some_and(|(_, saving)| saving == text)
    }

    /// Whether all edits are written once the saves that were asked for have ended.
    fn is_saving_all(&self) -> bool {
        let Some((_, saving)) = &self.saving else {
            return false;
        };
        !self.is_other && self.again.as_ref().unwrap_or(saving) == self.text()
    }
}

/// The file that was asked for.
#[derive(Debug)]
enum File {
    LookedUp { job: usize, closed: Vec<usize> },
    Waits(Next),
}

#[derive(Debug)]
struct Reading {
    job: usize,
    /// `None` for the shown file.
    next: Option<Next>,
    /// The count of changes of the text that may go.
    let_go: Option<usize>,
    /// It is shown because nothing else is.
    is_stand_in: bool,
}

#[derive(Debug)]
enum Work {
    LookUp {
        file: usize,
        by_link: bool,
    },
    Read(usize),
    Save {
        file: usize,
        text: String,
        expected: Vec<Disk>,
    },
}

#[derive(Debug)]
enum Found {
    /// And whether it is there.
    LookedUp {
        file: usize,
        by_link: bool,
        is_there: bool,
    },
    Read {
        file: usize,
        disk: Disk,
    },
    /// And what the file has, if that is not what was expected.
    Saved {
        text: String,
        other: Option<Disk>,
    },
}

#[derive(Debug)]
pub(super) struct Table {
    pub(super) disk: Vec<Disk>,
    /// The files of the list, and whether each is struck through.
    pub(super) listed: Vec<(usize, bool)>,
    pub(super) page: Option<Page>,
    pub(super) question: Option<Question>,
    /// The messages above the question.
    pub(super) failures: Vec<Failure>,
    pub(super) has_quit: bool,
    file: Option<File>,
    leave: Option<Next>,
    reading: Option<Reading>,
    jobs: usize,
    work: VecDeque<(usize, Work)>,
    found: VecDeque<(usize, Found)>,
}

impl Table {
    /// The app with file 0 shown.
    pub(super) fn new(texts: &[&str]) -> Self {
        let disk = texts.iter().map(|text| Disk::Text((*text).to_owned()));
        Self {
            disk: disk.collect(),
            listed: vec![(0, false)],
            page: Some(Page::new(0, texts[0].to_owned())),
            question: None,
            failures: Vec::new(),
            has_quit: false,
            file: None,
            leave: None,
            reading: None,
            jobs: 0,
            work: VecDeque::new(),
            found: VecDeque::new(),
        }
    }

    /// Whether nothing is under way or waits.
    pub(super) fn is_at_rest(&self) -> bool {
        let is_saving = self.page.as_ref().is_some_and(|page| page.saving.is_some());
        self.file.is_none() && self.leave.is_none() && self.reading.is_none() && !is_saving
    }

    fn shown(&self) -> Option<usize> {
        self.page.as_ref().map(|page| page.file)
    }

    fn is_edited(&self) -> bool {
        self.page.as_ref().is_some_and(Page::is_edited)
    }

    fn asked(&self) -> Option<Next> {
        match self.question.as_ref()? {
            Question::Unsaved(next) => Some(*next),
            Question::Changed { next, .. } => *next,
        }
    }

    fn is_quitting(&self) -> bool {
        self.leave == Some(Next::Quit) || self.asked() == Some(Next::Quit)
    }

    fn submit(&mut self, work: Work) -> usize {
        self.jobs += 1;
        self.work.push_back((self.jobs, work));
        self.jobs
    }

    /// Shows a message, unless it is shown already.
    fn fail(&mut self, file: usize, disk: &Disk, by_link: bool) {
        let failure = Failure {
            file,
            is_gone: *disk == Disk::Gone,
            by_link,
        };
        if self.failures.last() != Some(&failure) {
            self.failures.push(failure);
        }
    }

    // What the user does.

    pub(super) fn types(&mut self, text: &str) {
        if let Some(page) = &mut self.page {
            page.texts.truncate(page.at + 1);
            page.texts.push(format!("{}{text}", page.texts[page.at]));
            page.at += 1;
            page.changes += 1;
        }
    }

    pub(super) fn undoes(&mut self) {
        if let Some(page) = self.page.as_mut().filter(|page| page.at > 0) {
            page.at -= 1;
            page.changes += 1;
        }
    }

    pub(super) fn redoes(&mut self) {
        if let Some(page) = &mut self.page
            && page.at + 1 < page.texts.len()
        {
            page.at += 1;
            page.changes += 1;
        }
    }

    pub(super) fn saves(&mut self) {
        self.keep_edits();
        let is_edited = self.is_edited();
        let Some(page) = &mut self.page else {
            return;
        };
        if page.saving.is_some() {
            page.again = Some(page.text().to_owned());
        } else if is_edited {
            self.write(None);
        } else {
            self.go_on();
        }
    }

    /// Chooses a file, closes the shown one or quits.
    pub(super) fn asks(&mut self, next: Next) {
        if self.is_quitting() && next != Next::Quit {
            return;
        }
        if matches!(next, Next::Show { .. }) {
            self.supersede();
        }
        self.advance(next);
    }

    /// Clicks a link to a file, or drops a file.
    pub(super) fn looks_up(&mut self, file: usize, by_link: bool) {
        if self.is_quitting() {
            return;
        }
        self.supersede();
        let job = self.submit(Work::LookUp { file, by_link });
        let closed = Vec::new();
        self.file = Some(File::LookedUp { job, closed });
    }

    /// Closes the window.
    pub(super) fn closes_the_window(&mut self) {
        let is_saving_all = self.page.as_ref().is_some_and(Page::is_saving_all);
        if !self.is_edited() {
            self.has_quit = true;
        } else if is_saving_all && self.question.is_none() && !self.is_quitting() {
            self.leave = Some(Next::Quit);
        } else {
            self.ask(Next::Quit);
        }
    }

    pub(super) fn replies(&mut self, reply: Reply) {
        if self.failures.pop().is_some() {
            return;
        }
        let Some(question) = self.question.take() else {
            return;
        };
        let let_go = self.page.as_ref().map(|page| page.changes);
        if matches!(reply, Reply::Save | Reply::Overwrite | Reply::Cancel) {
            self.keep_edits();
        }
        if matches!(reply, Reply::Discard | Reply::Overwrite | Reply::Reload)
            && let Some(page) = &mut self.page
        {
            page.again = None;
        }
        match (question, reply) {
            (_, Reply::Cancel) => self.go_on(),
            (Question::Unsaved(next), Reply::Save) => {
                self.wait(next);
                self.saves();
            }
            (Question::Unsaved(next), _) => self.run(next, let_go),
            (Question::Changed { next, version, .. }, reply) => {
                if let Some(next) = next {
                    self.wait(next);
                }
                if reply == Reply::Overwrite {
                    self.write(Some(version));
                } else {
                    self.read(None, let_go, false);
                }
            }
        }
    }

    // What the system does.

    /// Another program has written the shown file, and the watcher tells so.
    pub(super) fn is_told(&mut self) {
        let Some(file) = self.shown() else {
            return;
        };
        let disk = self.disk[file].clone();
        let Disk::Text(text) = &disk else {
            return;
        };
        let again = self.reading.take_if(|reading| reading.next.is_none());
        let Some(page) = &mut self.page else {
            return;
        };
        let is_free = |again: Reading| !page.is_edited() || again.let_go == Some(page.changes);
        if again.is_some_and(is_free) || !page.is_edited() && !page.holds(text) {
            self.replace(file, text.clone());
        } else if page.holds(text) {
            page.is_other = false;
        } else {
            self.finds(disk);
        }
        self.go_on();
    }

    /// The worker does the job that waits longest.
    pub(super) fn works(&mut self) {
        let Some((job, work)) = self.work.pop_front() else {
            return;
        };
        let found = match work {
            Work::LookUp { file, by_link } => Found::LookedUp {
                file,
                by_link,
                is_there: self.disk[file] != Disk::Gone,
            },
            Work::Read(file) => Found::Read {
                file,
                disk: self.disk[file].clone(),
            },
            Work::Save {
                file,
                text,
                expected,
            } => {
                let disk = self.disk[file].clone();
                let is_expected = expected.contains(&disk) || disk == Disk::Gone;
                if is_expected {
                    self.disk[file] = Disk::Text(text.clone());
                }
                Found::Saved {
                    text,
                    other: (!is_expected).then_some(disk),
                }
            }
        };
        self.found.push_back((job, found));
    }

    /// The oldest answer of the worker reaches the app.
    pub(super) fn hears(&mut self) {
        let Some((job, found)) = self.found.pop_front() else {
            return;
        };
        match found {
            Found::LookedUp {
                file,
                by_link,
                is_there,
            } => self.is_looked_up(
                job,
                Next::Show { file, by_link },
                file,
                is_there || !by_link,
            ),
            Found::Read { file, disk } => self.is_read(job, file, disk),
            Found::Saved { text, other } => self.is_saved(job, text, other),
        }
    }

    fn is_looked_up(&mut self, job: usize, next: Next, file: usize, is_there: bool) {
        let is_it =
            |waits: &mut File| matches!(waits, File::LookedUp { job: own, .. } if *own == job);
        let Some(File::LookedUp { closed, .. }) = self.file.take_if(is_it) else {
            return;
        };
        if closed.contains(&file) {
            return;
        }
        if is_there || self.shown() == Some(file) {
            self.file = Some(File::Waits(next));
        } else {
            self.strike(file);
            self.fail(file, &Disk::Gone, true);
        }
        self.go_on();
    }

    fn is_read(&mut self, job: usize, file: usize, disk: Disk) {
        let Some(reading) = self.reading.take_if(|reading| reading.job == job) else {
            return;
        };
        let is_let_go = |page: &Page| reading.let_go == Some(page.changes);
        let page = self.page.as_ref();
        let is_free = page.is_none_or(|page| !page.is_edited() || is_let_go(page));
        match (reading.next, disk) {
            (Some(next), Disk::Text(_)) if !is_free => self.file = Some(File::Waits(next)),
            (Some(_), Disk::Text(text)) => {
                self.replace(file, text);
                match self.listed.iter_mut().find(|(listed, _)| *listed == file) {
                    Some((_, is_struck)) => *is_struck = false,
                    None => self.listed.push((file, false)),
                }
            }
            (Some(next), disk) => {
                let by_link = matches!(next, Next::Show { by_link: true, .. });
                let is_listed = self.listed.iter().any(|(listed, _)| *listed == file);
                if disk == Disk::Gone && (by_link || is_listed) {
                    self.strike(file);
                }
                if disk != Disk::Gone || by_link || !is_listed {
                    self.fail(file, &disk, by_link && disk == Disk::Gone);
                }
                if self.page.is_none() && !reading.is_stand_in {
                    let can_open =
                        |(listed, is_struck): &&(usize, bool)| !is_struck && *listed != file;
                    let last = self.listed.iter().rev().find(can_open);
                    if let Some((file, _)) = last.copied() {
                        self.stand_in(file);
                    }
                }
            }
            (None, Disk::Text(text)) if is_free => self.replace(file, text),
            (None, Disk::Text(text)) => {
                let page = self.page.as_mut().expect("it has edits");
                if page.holds(&text) {
                    page.is_other = false;
                } else {
                    self.finds(Disk::Text(text));
                }
            }
            (None, disk) => {
                self.fail(file, &disk, false);
                if self.is_edited() {
                    self.finds(disk);
                }
            }
        }
        self.go_on();
    }

    fn is_saved(&mut self, job: usize, text: String, other: Option<Disk>) {
        let is_it = |page: &&mut Page| page.saving.as_ref().is_some_and(|(own, _)| *own == job);
        let Some(page) = self.page.as_mut().filter(is_it) else {
            return;
        };
        page.saving = None;
        let again = page.again.take();
        if let Some(other) = other {
            if matches!(&self.reading, Some(Reading { next: None, .. })) {
                page.is_other = true;
            } else {
                self.finds(other);
            }
            return;
        }
        page.saved = text;
        page.told.take_if(|(_, is_during_save)| !*is_during_save);
        page.is_other = page.is_other && page.told.is_some();
        if again.is_some() {
            self.saves();
        } else {
            self.go_on();
        }
    }
}

impl Next {
    fn is_file(self) -> bool {
        matches!(self, Self::Show { .. })
    }

    fn is_about(self, file: usize) -> bool {
        matches!(self, Self::Show { file: own, .. } if own == file)
    }
}
