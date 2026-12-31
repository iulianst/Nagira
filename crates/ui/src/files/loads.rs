//! Documents that are read on the file worker: asking for one, and taking it when it arrives.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nagira_i18n::Message;
use rune::Tx;

use super::{Listed, Loaded, show_opened};
use crate::changes::{look_again, next_look, set_missing};
use crate::dialog::Next;
use crate::document::{Document, Seen};
use crate::io::{Job, LoadFailure};
use crate::links::open::show_heading;
use crate::request::Reading;
use crate::watch::Look;
use crate::{State, edits};

/// A document for the worker to read.
#[derive(Clone, Debug)]
pub(crate) struct LoadRequest {
    pub(crate) path: PathBuf,
    /// The number that the record of requests knows it by, if the user waits for it.
    number: Option<u64>,
    /// Which look it is, if it is one at a file that has changed.
    look: Option<Look>,
}

impl LoadRequest {
    pub(crate) fn asked(path: PathBuf, number: u64) -> Self {
        Self {
            path,
            number: Some(number),
            look: None,
        }
    }

    /// The first look at the file at `path`, which has changed.
    #[cfg(test)]
    pub(crate) fn look(path: PathBuf) -> Self {
        Self::look_of(path, Look::default())
    }

    /// `look` at the file at `path`, which has changed.
    pub(crate) fn look_of(path: PathBuf, look: Look) -> Self {
        Self {
            path,
            number: None,
            look: Some(look),
        }
    }

    /// One read for this one and a `later` one of the same file. The record has one reading only, the newest.
    pub(crate) fn joined(self, later: &Self) -> Self {
        Self {
            path: self.path,
            number: self.number.max(later.number),
            look: later.look.or(self.look),
        }
    }
}

/// Has the worker read the file of `next`, to show it. The unsaved edits of the text at revision `let_go` may go for it.
pub(super) fn read(s: &mut State, tx: &mut Tx, next: Next, let_go: Option<u64>) {
    if let Some(path) = next.file().map(Path::to_path_buf) {
        let number = s.request.read(Some(next), let_go);
        s.submit(tx, Job::Load(LoadRequest::asked(path, number)));
    }
}

/// Has the worker read the listed file at `path`, to show it since nothing else is. A file that the user has asked for
/// and that is still looked up takes its place.
pub(super) fn show_stand_in(s: &mut State, tx: &mut Tx, path: PathBuf) {
    let number = s.request.read_stand_in(Next::Show(path.clone()));
    s.submit(tx, Job::Load(LoadRequest::asked(path, number)));
}

/// Has the worker read the shown file again. The unsaved edits of the text at revision `let_go` may go for it.
pub(crate) fn read_again(s: &mut State, tx: &mut Tx, let_go: Option<u64>) {
    if let Some(path) = s.shown_path().map(Path::to_path_buf) {
        let number = s.request.read(None, let_go);
        s.submit(tx, Job::Load(LoadRequest::asked(path, number)));
    }
}

/// Whether what was read can change the page, ask or show a message. Text that is being composed has to be written
/// before that.
pub(crate) fn changes_page(
    s: &State,
    request: &LoadRequest,
    result: &Result<Loaded, LoadFailure>,
) -> bool {
    let is_asked = request
        .number
        .is_some_and(|number| s.request.is_reading(number));
    let is_shown = s.shown_path() == Some(request.path.as_path());
    let is_news = match result {
        Ok(loaded) => !s
            .doc
            .as_ref()
            .is_some_and(|doc| doc.holds(&loaded.text, loaded.has_bom)),
        Err(failure) => !failure.is_missing && !is_open(s, request.look, failure),
    };
    is_asked || request.look.is_some() && is_shown && is_news
}

/// Takes a document that was read. If it is the one that is waited for, it replaces no edits but those that the user let
/// go for it, and asks about others. Else it can still be a look at the shown file. Both set or end the mark of a file
/// that is gone.
pub(crate) fn loaded(
    s: &mut State,
    tx: &mut Tx,
    request: LoadRequest,
    result: Result<Loaded, LoadFailure>,
) {
    let LoadRequest { path, number, look } = request;
    if look.is_some() {
        let is_missing = result.as_ref().is_err_and(|failure| failure.is_missing);
        set_missing(s, &path, is_missing);
    }
    let is_shown = s.shown_path() == Some(path.as_path());
    let is_asked = number.is_some_and(|number| s.request.is_reading(number));
    let failure = result.as_ref().err();
    let is_open = !is_asked && failure.is_some_and(|failure| is_open(s, look, failure));
    if let Some(doc) = s.doc.as_mut().filter(|_| is_shown) {
        match failure {
            None => doc.set_unsettled(None),
            // Only the page still has the text then, so it counts as unsaved.
            Some(failure) if failure.is_no_text() => {
                if !doc.has_only_copy() {
                    s.request.keep_only_copy();
                }
                if is_open {
                    doc.set_unsettled(failure.bytes.clone());
                } else {
                    doc.found(Arc::new(Seen::Other(failure.bytes.clone())));
                }
            }
            Some(_) => {}
        }
    }
    match number.and_then(|number| s.request.take_reading(number)) {
        Some(reading) => {
            let is_free = is_free(s, &reading);
            match reading.next {
                Some(next) => {
                    let is_failed = result.is_err();
                    opened(s, tx, next, is_free, result);
                    if is_failed && !reading.is_stand_in {
                        fill_page(s, tx, &path);
                    }
                }
                None => read_once_more(s, tx, is_free, result),
            }
        }
        None => {
            if let Some(look) = look.filter(|_| is_shown) {
                if is_open {
                    look_again(s, look);
                } else {
                    looked(s, result);
                }
            }
        }
    }
    edits::go_on(s, tx);
}

/// Whether another look has to tell what the shown file has, since `look` ended with `failure`: another program can keep
/// the file from being read, or be in the middle of writing it. What is no text counts once two looks have found the
/// same. The last look counts in any case.
fn is_open(s: &State, look: Option<Look>, failure: &LoadFailure) -> bool {
    let is_settled = |doc: &Document| {
        doc.unsettled()
            .is_some_and(|bytes| failure.bytes.as_ref() == Some(bytes))
    };
    let is_known =
        failure.is_missing || failure.is_no_text() && s.doc.as_ref().is_some_and(is_settled);
    !is_known && look.is_some_and(|look| next_look(s, look).is_some())
}

/// Takes what a look found the shown file to have when nobody asked for it.
fn looked(s: &mut State, result: Result<Loaded, LoadFailure>) {
    match result {
        Ok(loaded) => edits::apply_disk(s, loaded),
        Err(failure) if failure.is_missing => {}
        Err(failure) => s.report(Message::OpenFailed, &failure.error),
    }
}

/// Whether what was read can take the place of the shown document: that has no unsaved edits, or the user let them go
/// for this and has not touched the text since.
fn is_free(s: &State, reading: &Reading) -> bool {
    let is_let_go = |doc: &Document| reading.let_go == Some(doc.edit.content_revision());
    s.doc
        .as_ref()
        .is_none_or(|doc| !doc.is_dirty() || is_let_go(doc))
}

/// Shows the file of `next`, which was read, at its start or where the link leads.
fn opened(
    s: &mut State,
    tx: &mut Tx,
    next: Next,
    is_free: bool,
    result: Result<Loaded, LoadFailure>,
) {
    if result.is_ok() && !is_free {
        // It waits until the edits are written or answered for.
        s.request.put(next);
        return;
    }
    let (path, followed) = match next {
        Next::Show(path) | Next::Open(path) => (path, None),
        Next::Follow(path, followed) => (path, Some(followed)),
        Next::Close(_) | Next::Quit => return,
    };
    match result {
        Ok(loaded) => {
            show_opened(s, tx, path, loaded);
            match followed {
                Some(followed) => show_heading(s, tx, &followed),
                None => tx.scroll_to_y("doc", 0.0),
            }
        }
        Err(failure) if failure.gone && (followed.is_some() || s.index_of(&path).is_some()) => {
            set_missing(s, &path, true);
            if let Some(followed) = followed {
                s.report(Message::FileNotFound, &followed.shown);
            }
        }
        Err(failure) => s.report(Message::OpenFailed, &failure.error),
    }
}

/// Shows a file of the list if nothing is shown: the shown one was closed for the file at `failed`, which cannot be
/// opened.
fn fill_page(s: &mut State, tx: &mut Tx, failed: &Path) {
    let can_open = |listed: &&Listed| !listed.missing && listed.file.path != failed;
    let last = s.files.iter().rev().find(can_open);
    if let Some(path) = last.map(|listed| listed.file.path.clone())
        && s.doc.is_none()
    {
        show_stand_in(s, tx, path);
    }
}

/// Takes the shown file, which the worker has read again. If that failed, the edits stay.
fn read_once_more(s: &mut State, tx: &Tx, is_free: bool, result: Result<Loaded, LoadFailure>) {
    match result {
        Ok(loaded) if is_free => {
            s.reload_shown(loaded);
            // There are no edits left to ask about.
            edits::end_question(s, tx);
        }
        Ok(loaded) => edits::apply_disk(s, loaded),
        Err(failure) => {
            s.report(Message::OpenFailed, &failure.error);
            if s.doc.as_ref().is_some_and(Document::is_dirty) {
                edits::ask_about_change(s, Arc::new(Seen::Other(failure.bytes)));
            }
        }
    }
}
