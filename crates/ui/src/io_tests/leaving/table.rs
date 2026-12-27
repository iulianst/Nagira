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
    is_save: bool,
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
    /// What the file was last found to have in place of a text of the page's own.
    other: Option<Disk>,
    /// What is no text there, if another look has to tell whether it stays.
    unsettled: Option<Disk>,
    /// What the user was asked about last, and the job of the newest save that was under way then, or 0.
    told: Option<(Disk, usize)>,
    /// The saves under way, oldest first.
    saves: Vec<(usize, String)>,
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
            other: None,
            unsettled: None,
            told: None,
            saves: Vec::new(),
            again: None,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.texts[self.at]
    }

    pub(super) fn is_edited(&self) -> bool {
        self.other.is_some()
            || self.unsettled.is_some()
            || !self.saves.is_empty()
            || self.saved != self.text()
    }

    /// The texts of the page's own.
    fn own_texts(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.saved).chain(self.saves.iter().map(|(_, text)| text))
    }

    /// Whether a file with `text` has a text of the page's own. If so, that is noted.
    fn finds_own(&mut self, text: &str) -> bool {
        let is_own = self.own_texts().any(|own| own == text);
        if is_own {
            text.clone_into(&mut self.saved);
            self.other = None;
        }
        is_own
    }

    /// The file is found to have no text. If that is new, the permission to drop the edits for another file ends.
    fn has_no_text_now(&self, reading: &mut Option<Reading>) {
        let is_known = self.unsettled.is_some() || matches!(self.other, Some(Disk::Garbled(_)));
        if let Some(reading) = reading.as_mut().filter(|reading| reading.next.is_some())
            && !is_known
        {
            reading.let_go = None;
        }
    }

    fn newest_save(&self) -> usize {
        self.saves.last().map_or(0, |(job, _)| *job)
    }

    /// Whether all edits are written once the saves that were asked for have ended.
    fn is_saving_all(&self) -> bool {
        let Some((_, last)) = self.saves.last() else {
            return false;
        };
        self.other.is_none()
            && self.unsettled.is_none()
            && self.again.as_ref().unwrap_or(last) == self.text()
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
        job: usize,
        file: usize,
        by_link: bool,
    },
    Read(Read),
    Save {
        job: usize,
        file: usize,
        text: String,
        expected: Vec<Disk>,
        is_overwrite: bool,
    },
}

/// A read for the user, a look since the file has changed, or both.
#[derive(Debug)]
struct Read {
    file: usize,
    job: Option<usize>,
    is_look: bool,
}

/// How a save ended.
#[derive(Debug)]
enum End {
    Written,
    /// The file has something else than was expected.
    Other(Disk),
    Failed,
}

#[derive(Debug)]
enum Found {
    /// And whether it is there.
    LookedUp {
        job: usize,
        file: usize,
        by_link: bool,
        is_there: bool,
    },
    Read(Read, Disk),
    Saved {
        job: usize,
        file: usize,
        end: End,
        is_overwrite: bool,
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
    /// Whether the app has a watcher, which looks again.
    pub(super) is_watched: bool,
    file: Option<File>,
    leave: Option<Next>,
    reading: Option<Reading>,
    jobs: usize,
    /// The lines of jobs, each with its file. That for looking up has none.
    lines: Vec<(Option<usize>, VecDeque<Work>)>,
    found: VecDeque<Found>,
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
            is_watched: false,
            file: None,
            leave: None,
            reading: None,
            jobs: 0,
            lines: Vec::new(),
            found: VecDeque::new(),
        }
    }

    /// Whether nothing is under way or waits.
    pub(super) fn is_at_rest(&self) -> bool {
        let is_saving = self
            .page
            .as_ref()
            .is_some_and(|page| !page.saves.is_empty());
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

    fn next_job(&mut self) -> usize {
        self.jobs += 1;
        self.jobs
    }

    /// Puts `work` into its line. A save goes before the read that waits, and two reads become one.
    fn submit(&mut self, work: Work) {
        let file = match &work {
            Work::LookUp { .. } => None,
            Work::Read(read) => Some(read.file),
            Work::Save { file, .. } => Some(*file),
        };
        if !self.lines.iter().any(|(own, _)| *own == file) {
            self.lines.push((file, VecDeque::new()));
        }
        let line = self.lines.iter_mut().find(|(own, _)| *own == file);
        let (_, line) = line.expect("it was put there");
        match (line.back_mut(), work) {
            (Some(Work::Read(waits)), Work::Read(read)) => {
                waits.job = waits.job.max(read.job);
                waits.is_look |= read.is_look;
            }
            (Some(Work::Read(_)), save) => line.insert(line.len() - 1, save),
            (_, work) => line.push_back(work),
        }
    }

    /// Shows a message, unless it is shown already.
    fn fail(&mut self, file: usize, disk: &Disk, by_link: bool) {
        self.shows(Failure {
            file,
            is_gone: *disk == Disk::Gone,
            by_link,
            is_save: false,
        });
    }

    fn shows(&mut self, failure: Failure) {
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
        if !page.saves.is_empty() {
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
        let job = self.next_job();
        self.submit(Work::LookUp { job, file, by_link });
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

    /// The watcher tells that the shown file has changed.
    pub(super) fn looks(&mut self) {
        if let Some(file) = self.shown() {
            self.submit(Work::Read(Read {
                file,
                job: None,
                is_look: true,
            }));
        }
    }

    /// The worker does the first job of one of the lines, which are counted around. A save may fail.
    pub(super) fn works(&mut self, line: usize, is_failing: bool) {
        let Some(at) = line.checked_rem(self.lines.len()) else {
            return;
        };
        let work = self.lines[at].1.pop_front();
        if self.lines[at].1.is_empty() {
            self.lines.remove(at);
        }
        self.found.push_back(match work.expect("no line is empty") {
            Work::LookUp { job, file, by_link } => Found::LookedUp {
                job,
                file,
                by_link,
                is_there: self.disk[file] != Disk::Gone,
            },
            Work::Read(read) => {
                let disk = self.disk[read.file].clone();
                Found::Read(read, disk)
            }
            Work::Save {
                job,
                file,
                text,
                expected,
                is_overwrite,
            } => {
                let disk = self.disk[file].clone();
                let end = if is_failing {
                    End::Failed
                } else if expected.contains(&disk) || disk == Disk::Gone {
                    self.disk[file] = Disk::Text(text);
                    End::Written
                } else {
                    End::Other(disk)
                };
                Found::Saved {
                    job,
                    file,
                    end,
                    is_overwrite,
                }
            }
        });
    }

    /// The oldest answer of the worker reaches the app.
    pub(super) fn hears(&mut self) {
        match self.found.pop_front() {
            None => {}
            Some(Found::LookedUp {
                job,
                file,
                by_link,
                is_there,
            }) => {
                let next = Next::Show { file, by_link };
                self.is_looked_up(job, next, file, is_there || !by_link);
            }
            Some(Found::Read(read, disk)) => {
                if read.is_look {
                    self.strike(read.file, disk == Disk::Gone);
                }
                let is_it = |reading: &mut Reading| Some(reading.job) == read.job;
                let is_asked = self.reading.as_mut().is_some_and(is_it);
                let is_sure = is_asked || !read.is_look || !self.is_watched;
                let mut has_to_look_again = false;
                if let Some(page) = self.page.as_mut().filter(|page| page.file == read.file) {
                    match &disk {
                        Disk::Gone => {}
                        Disk::Text(_) => page.unsettled = None,
                        Disk::Garbled(_) => {
                            page.has_no_text_now(&mut self.reading);
                            has_to_look_again = !is_sure && page.unsettled.as_ref() != Some(&disk);
                            if has_to_look_again {
                                page.unsettled = Some(disk.clone());
                            } else {
                                page.other = Some(disk.clone());
                                page.unsettled = None;
                            }
                        }
                    }
                }
                match self.reading.take_if(is_it) {
                    Some(reading) => self.is_read(&reading, read.file, disk),
                    None if has_to_look_again => {}
                    None if read.is_look && self.shown() == Some(read.file) => {
                        self.is_seen(read.file, disk);
                    }
                    None => {}
                }
                self.go_on();
            }
            Some(Found::Saved {
                job,
                file,
                end,
                is_overwrite,
            }) => self.is_saved(job, file, end, is_overwrite),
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
            self.strike(file, true);
            self.fail(file, &Disk::Gone, true);
        }
        self.go_on();
    }

    /// What the user waited for was read.
    fn is_read(&mut self, reading: &Reading, file: usize, disk: Disk) {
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
                    self.strike(file, true);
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
                if !page.finds_own(&text) {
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
    }

    /// The shown file was looked at, and nobody waited for that.
    fn is_seen(&mut self, file: usize, disk: Disk) {
        let is_edited = self.is_edited();
        let is_reading_again = matches!(&self.reading, Some(Reading { next: None, .. }));
        let page = self.page.as_mut().expect("the file is shown");
        match &disk {
            Disk::Gone => {}
            Disk::Garbled(_) => self.fail(file, &disk, false),
            Disk::Text(text) if page.finds_own(text) => {}
            Disk::Text(_) if is_edited && is_reading_again => page.other = Some(disk),
            Disk::Text(_) if is_edited => self.finds(disk),
            Disk::Text(text) => self.replace(file, text.clone()),
        }
    }

    fn is_saved(&mut self, job: usize, file: usize, end: End, is_overwrite: bool) {
        if matches!(end, End::Failed) {
            self.shows(Failure {
                file,
                is_gone: false,
                by_link: false,
                is_save: true,
            });
        }
        let is_it = |page: &&mut Page| page.saves.iter().any(|(own, _)| *own == job);
        let Some(page) = self.page.as_mut().filter(is_it) else {
            return;
        };
        let (ended, rest) = page.saves.drain(..).partition(|(own, _)| *own == job);
        let (ended, rest): (Vec<_>, Vec<_>) = (ended, rest);
        page.saves = rest;
        let is_last = page.saves.is_empty();
        let again = page.again.take_if(|_| is_last);
        let is_asking = match end {
            End::Written => {
                page.saved = ended.into_iter().map(|(_, text)| text).collect();
                page.other = None;
                page.unsettled = None;
                page.told.take_if(|(_, newest)| *newest < job);
                if again.is_some() {
                    self.saves();
                    return;
                }
                false
            }
            End::Other(disk) => {
                if matches!(disk, Disk::Garbled(_)) {
                    page.has_no_text_now(&mut self.reading);
                }
                page.other = Some(disk);
                page.unsettled = None;
                true
            }
            End::Failed => is_overwrite,
        };
        let is_reading_again = matches!(&self.reading, Some(Reading { next: None, .. }));
        if let Some(other) = page.other.clone()
            && is_asking
            && is_last
            && !is_reading_again
        {
            self.finds(other);
        }
        self.go_on();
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
