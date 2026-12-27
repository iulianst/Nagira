//! What follows from the events: what waits goes on, asks or is given up.

use super::*;

impl Table {
    /// What was asked for before is given up. Only the shown file is still read again, and a change still asked about.
    pub(super) fn supersede(&mut self) {
        self.file = None;
        self.leave = None;
        self.reading.take_if(|reading| reading.next.is_some());
        self.supersede_question();
    }

    /// Nothing follows the question any more. One about edits is gone then.
    fn supersede_question(&mut self) {
        match &mut self.question {
            Some(Question::Changed { next, .. }) => *next = None,
            _ => self.question = None,
        }
    }

    pub(super) fn keep_edits(&mut self) {
        self.reading.take_if(|reading| reading.next.is_none());
        if let Some(reading) = &mut self.reading {
            reading.let_go = None;
        }
    }

    pub(super) fn wait(&mut self, next: Next) {
        if next.is_file() {
            self.file = Some(File::Waits(next));
        } else {
            self.leave = Some(next);
        }
    }

    /// Takes what waits: closing and quitting, then the file.
    pub(super) fn waiting(&mut self) -> Option<Next> {
        if let Some(leave) = self.leave.take() {
            return Some(leave);
        }
        match self.file.take_if(|file| matches!(file, File::Waits(_))) {
            Some(File::Waits(next)) => Some(next),
            _ => None,
        }
    }

    pub(super) fn go_on(&mut self) {
        if !self.is_edited()
            && let Some(question) = self.question.take()
            && let Question::Unsaved(next)
            | Question::Changed {
                next: Some(next), ..
            } = question
        {
            self.wait(next);
        }
        let is_reading_again = matches!(&self.reading, Some(Reading { next: None, .. }));
        if self.question.is_none()
            && !is_reading_again
            && let Some(next) = self.waiting()
        {
            self.advance(next);
        }
    }

    pub(super) fn advance(&mut self, next: Next) {
        let leaves_edits = self.is_edited()
            && match next {
                Next::Show { file, .. } => self.shown() != Some(file),
                Next::Close(file) => self.shown() == Some(file),
                Next::Quit => true,
            };
        if !leaves_edits {
            self.run(next, None);
        } else if self.page.as_ref().is_some_and(Page::is_saving_all) {
            self.wait(next);
        } else {
            self.ask(next);
        }
    }

    pub(super) fn ask(&mut self, next: Next) {
        self.leave = None;
        if next.is_file() {
            self.keep_edits();
        }
        self.question = Some(Question::Unsaved(next));
    }

    pub(super) fn run(&mut self, next: Next, let_go: Option<usize>) {
        match next {
            Next::Show { file, .. } if self.shown() == Some(file) => {}
            Next::Show { .. } => self.read(Some(next), let_go, false),
            Next::Close(file) => self.close(file),
            Next::Quit => self.has_quit = true,
        }
    }

    pub(super) fn close(&mut self, file: usize) {
        let Some(index) = self.listed.iter().position(|(listed, _)| *listed == file) else {
            self.go_on();
            return;
        };
        self.listed.remove(index);
        // Another file can have come since the user closed this one.
        let is_shown = self.shown() == Some(file);
        let is_awaited = self.file.is_some() || self.reading.is_some();
        let is_page_empty = is_shown || self.page.is_none() && is_awaited;
        if self.asked().is_some_and(|next| next.is_about(file)) {
            self.supersede_question();
        }
        if is_shown {
            self.page = None;
            self.question = None;
            self.reading.take_if(|reading| reading.next.is_none());
        }
        match &mut self.file {
            Some(File::LookedUp { closed, .. }) => closed.push(file),
            Some(File::Waits(next)) if next.is_about(file) => self.file = None,
            _ => {}
        }
        let is_dropped =
            |reading: &mut Reading| reading.next.is_some_and(|next| next.is_about(file));
        self.reading.take_if(is_dropped);
        let is_known = self.reading.is_some() || matches!(self.file, Some(File::Waits(_)));
        let neighbour = self.listed.get(index).or(self.listed.last());
        if let Some((file, _)) = neighbour.copied().filter(|_| is_page_empty && !is_known) {
            self.stand_in(file);
        }
        self.go_on();
    }

    pub(super) fn stand_in(&mut self, file: usize) {
        let by_link = false;
        self.read(Some(Next::Show { file, by_link }), None, true);
    }

    pub(super) fn read(&mut self, next: Option<Next>, let_go: Option<usize>, is_stand_in: bool) {
        let file = match next {
            Some(Next::Show { file, .. }) => file,
            _ => self.shown().expect("a file is shown"),
        };
        let job = self.next_job();
        self.submit(Work::Read(Read {
            file,
            job: Some(job),
            is_look: false,
        }));
        let reading = Reading {
            job,
            next,
            let_go,
            is_stand_in,
        };
        let earlier = self
            .reading
            .replace(reading)
            .and_then(|earlier| earlier.next);
        if let Some(earlier) = earlier.filter(|_| next.is_none()) {
            self.wait(earlier);
        }
    }

    /// Saves the text, also over the `version` that the user chose to write over.
    pub(super) fn write(&mut self, version: Option<Disk>) {
        let Some(page) = &mut self.page else {
            return;
        };
        let mut expected: Vec<_> = page.own_texts().cloned().map(Disk::Text).collect();
        let is_overwrite = version.is_some();
        if let Some(version) = version {
            expected.push(version.clone());
            page.told = Some((version, page.newest_save()));
        }
        self.jobs += 1;
        let (job, file, text) = (self.jobs, page.file, page.text().to_owned());
        page.saves.push((job, text.clone()));
        self.submit(Work::Save {
            job,
            file,
            text,
            expected,
            is_overwrite,
        });
    }

    /// The file has something else than the document saw, which has edits. A question about an earlier change stays.
    pub(super) fn finds(&mut self, disk: Disk) {
        self.reading.take_if(|reading| reading.next.is_none());
        if let Some(page) = &mut self.page {
            page.other = Some(disk.clone());
            page.unsettled = None;
        }
        let (version, is_again) = if let Some(Question::Changed {
            version, is_again, ..
        }) = &self.question
        {
            (version.clone(), *is_again)
        } else {
            let told = self.page.as_ref().and_then(|page| page.told.as_ref());
            let is_again = told.is_some_and(|(told, _)| *told != disk);
            (disk, is_again)
        };
        if let Some(page) = &mut self.page {
            page.told = Some((version.clone(), page.newest_save()));
        }
        // A close that waits goes before the file that the question was about.
        if let Some(asked) = self.asked() {
            self.wait(asked);
        }
        let next = self.waiting();
        self.question = Some(Question::Changed {
            next,
            version,
            is_again,
        });
    }

    /// Another text takes the place of the page, so there is nothing left to ask about.
    pub(super) fn replace(&mut self, file: usize, text: String) {
        self.page = Some(Page::new(file, text));
        if let Some(reading) = &mut self.reading {
            reading.let_go = None;
        }
        let asked = self.asked();
        self.question = None;
        if let Some(next) = asked {
            self.wait(next);
        }
    }

    pub(super) fn strike(&mut self, file: usize, is_gone: bool) {
        if let Some((_, is_struck)) = self.listed.iter_mut().find(|(listed, _)| *listed == file) {
            *is_struck = is_gone;
        }
    }
}
