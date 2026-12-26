//! Documents that are read on the file worker: asking for one, and taking it when it arrives.

use std::path::{Path, PathBuf};

use nagira_i18n::Message;
use rune::Tx;

use super::{Listed, Loaded, show_opened};
use crate::changes::set_missing;
use crate::dialog::Next;
use crate::document::{Document, Seen};
use crate::io::{Job, LoadFailure};
use crate::links::open::show_heading;
use crate::request::Reading;
use crate::{State, edits};

/// A document for the worker to read.
#[derive(Clone, Debug)]
pub(crate) struct LoadRequest {
    pub(crate) path: PathBuf,
    /// The number that the record of requests knows it by.
    number: u64,
}

/// Has the worker read the file of `next`, to show it. The unsaved edits of the text at revision `let_go` may go for it.
pub(super) fn read(s: &mut State, tx: &mut Tx, next: Next, let_go: Option<u64>) {
    if let Some(path) = next.file().map(Path::to_path_buf) {
        let number = s.request.read(Some(next), let_go);
        s.submit(tx, Job::Load(LoadRequest { path, number }));
    }
}

/// Has the worker read the listed file at `path`, to show it since nothing else is. A file that the user has asked for
/// and that is still looked up takes its place.
pub(super) fn show_stand_in(s: &mut State, tx: &mut Tx, path: PathBuf) {
    let number = s.request.read_stand_in(Next::Show(path.clone()));
    s.submit(tx, Job::Load(LoadRequest { path, number }));
}

/// Has the worker read the shown file again. The unsaved edits of the text at revision `let_go` may go for it.
pub(crate) fn read_again(s: &mut State, tx: &mut Tx, let_go: Option<u64>) {
    if let Some(path) = s.shown_path().map(Path::to_path_buf) {
        let number = s.request.read(None, let_go);
        s.submit(tx, Job::Load(LoadRequest { path, number }));
    }
}

/// Takes a document that was read, if it is the one that is waited for. It replaces no edits but those that the user let
/// go for it, and asks about others.
pub(crate) fn loaded(
    s: &mut State,
    tx: &mut Tx,
    request: &LoadRequest,
    result: Result<Loaded, LoadFailure>,
) {
    let LoadRequest { path, number } = request.clone();
    s.when_written(tx, move |s, tx| {
        let Some(reading) = s.request.take_reading(number) else {
            return;
        };
        let is_free = is_free(s, &reading);
        match reading.next {
            Some(next) => {
                let is_failed = result.is_err();
                opened(s, tx, next, is_free, result);
                if is_failed && !reading.is_stand_in {
                    fill_page(s, tx, &path);
                }
            }
            None => read_once_more(s, is_free, result),
        }
        edits::go_on(s, tx);
    });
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
fn read_once_more(s: &mut State, is_free: bool, result: Result<Loaded, LoadFailure>) {
    match result {
        Ok(loaded) if is_free => take_again(s, loaded),
        Ok(loaded) => {
            edits::apply_disk(s, loaded);
        }
        Err(failure) => {
            s.report(Message::OpenFailed, &failure.error);
            if s.doc.as_ref().is_some_and(Document::is_dirty) {
                edits::ask_about_change(s, Seen::Other(failure.bytes));
            }
        }
    }
}

/// Puts what the file has in place of the shown document. There are no edits left to ask about.
fn take_again(s: &mut State, loaded: Loaded) {
    s.reload_shown(loaded);
    edits::end_question(s);
}

/// Takes what the watcher has read of the shown file as what the worker is reading again, since it is as new. Gives it
/// back if nothing is read again, or the edits are not to go.
pub(crate) fn take_early(s: &mut State, loaded: Loaded) -> Option<Loaded> {
    match s.request.take_reading_again() {
        Some(reading) if is_free(s, &reading) => {
            take_again(s, loaded);
            None
        }
        _ => Some(loaded),
    }
}
