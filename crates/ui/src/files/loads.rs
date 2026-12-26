//! Documents that are read on the file worker: asking for one, and taking it when it arrives.

use std::path::PathBuf;

use nagira_i18n::Message;
use rune::Tx;

use super::{Loaded, show_opened};
use crate::changes::set_missing;
use crate::dialog::{Next, Prompt};
use crate::document::Document;
use crate::io::{Job, LoadFailure};
use crate::links::open::{Followed, show_heading};
use crate::{State, edits};

/// The document being read.
#[derive(Clone, Debug)]
pub(crate) struct Pending {
    number: u64,
    pub(super) path: PathBuf,
    /// Whether it reads the shown file again, which choosing that file does not cancel.
    pub(super) reload: bool,
    /// Whether the app quits after it.
    quits: bool,
    /// Whether the shown file has changed since this was asked for, so what is read can be older than the file.
    is_old: bool,
    /// The text with unsaved edits that the user agreed to lose for it.
    let_go: Option<String>,
}

/// Makes what was asked for before out of date, also what waits for a save, and returns the number of what is asked for
/// now. Only a quit still happens.
pub(crate) fn supersede(s: &mut State) -> u64 {
    edits::drop_waiting_leave(s);
    s.load_number += 1;
    s.closed.clear();
    s.loading = s.loading.take().filter(|pending| pending.reload);
    s.load_number
}

/// Takes back that the edits may be lost, whatever was answered before: a file that is being read asks about them when it
/// arrives.
pub(crate) fn keep_edits(s: &mut State) {
    if let Some(pending) = &mut s.loading {
        pending.let_go = None;
    }
}

/// Drops the reading of the shown file again, if it is under way.
pub(crate) fn stop_reload(s: &mut State) {
    s.loading = s.loading.take().filter(|pending| !pending.reload);
}

/// Has the shown file read once more if it is being read again: it has changed since that was asked for.
pub(crate) fn mark_old(s: &mut State) {
    if let Some(pending) = &mut s.loading {
        pending.is_old = true;
    }
}

/// Whether the app quits once the shown file was read again.
pub(crate) fn quits_after_reload(s: &State) -> bool {
    s.loading.as_ref().is_some_and(|pending| pending.quits)
}

/// Why a document is read.
#[derive(Clone, Debug)]
pub(crate) enum Purpose {
    /// To list it, if it is not listed, and show it.
    Show,
    /// The same for a link, and to go to its heading.
    Follow(Followed),
    /// To read the shown file again, then do the leave that waits for that, if any.
    Reload(Option<Next>),
}

/// A document asked for and not yet read.
#[derive(Clone, Debug)]
pub(crate) struct LoadRequest {
    pub(crate) path: PathBuf,
    /// Which request this is. Only the latest is applied.
    number: u64,
    purpose: Purpose,
}

/// Asks for the document at `path`. It supersedes any load still under way.
pub(crate) fn request_load(s: &mut State, tx: &mut Tx, path: PathBuf, purpose: Purpose) {
    supersede(s);
    read(s, tx, path, purpose);
}

/// Has the worker read the document at `path`, as a part of what was asked for last.
pub(super) fn read(s: &mut State, tx: &mut Tx, path: PathBuf, purpose: Purpose) {
    let number = s.load_number;
    s.loading = Some(Pending {
        number,
        path: path.clone(),
        reload: matches!(purpose, Purpose::Reload(_)),
        quits: matches!(purpose, Purpose::Reload(Some(Next::Quit))),
        is_old: false,
        let_go: s.let_go.take(),
    });
    let request = LoadRequest {
        path,
        number,
        purpose,
    };
    s.submit(tx, Job::Load(request));
}

/// Takes a document that was read, unless a later request or a close has superseded it. It replaces
/// no edits but those that the user agreed to lose, and asks about others.
pub(crate) fn loaded(
    s: &mut State,
    tx: &mut Tx,
    request: LoadRequest,
    result: Result<Loaded, LoadFailure>,
) {
    s.when_written(tx, |s, tx| loaded_written(s, tx, request, result));
}

fn loaded_written(
    s: &mut State,
    tx: &mut Tx,
    request: LoadRequest,
    result: Result<Loaded, LoadFailure>,
) {
    // The file closed last and the neighbour that is shown for it can have the same number.
    let is_awaited =
        |pending: &mut Pending| pending.number == request.number && pending.path == request.path;
    let Some(pending) = s.loading.take_if(is_awaited) else {
        return;
    };
    let let_go = pending.let_go.as_deref();
    let edited = s
        .doc
        .as_ref()
        .is_some_and(|doc| doc.is_dirty() && let_go != Some(doc.text()));
    let LoadRequest {
        path,
        number,
        purpose,
    } = request;
    match purpose {
        Purpose::Reload(next) => {
            // A file asked for since then takes the place of the leave. A closed one does not come back. A quit stands.
            let is_latest = number == s.load_number;
            let next = next.filter(|next| match next {
                Next::Quit => true,
                Next::Open(path) | Next::Follow(path, _) => is_latest && !s.closed.contains(path),
                Next::Show(_) | Next::Close(_) => is_latest,
            });
            reloaded(s, tx, path, next, edited, pending.is_old, result);
        }
        Purpose::Show => opened(s, tx, path, None, edited, result),
        Purpose::Follow(followed) => opened(s, tx, path, Some(followed), edited, result),
    }
}

/// Shows the file that was read, at its start or where the link leads that was `followed`.
fn opened(
    s: &mut State,
    tx: &mut Tx,
    path: PathBuf,
    followed: Option<Followed>,
    edited: bool,
    result: Result<Loaded, LoadFailure>,
) {
    match result {
        // Asks about the edits, or waits for the save that is writing them.
        Ok(_) if edited && s.shown_path() != Some(path.as_path()) => {
            let next = match followed {
                Some(followed) => Next::Follow(path, followed),
                None => Next::Open(path),
            };
            edits::leave_or_run(s, tx, next);
        }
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

/// Puts the file read again in place of the shown one, and does the leave that waited for it. If the file changed once
/// more meanwhile, so that what was read `is_old`, it is read once more first, but not for a quit: a file that keeps
/// changing would hold it up. A failure is shown and the edits are kept.
fn reloaded(
    s: &mut State,
    tx: &mut Tx,
    path: PathBuf,
    next: Option<Next>,
    edited: bool,
    is_old: bool,
    result: Result<Loaded, LoadFailure>,
) {
    if s.shown_path() != Some(path.as_path()) {
        return;
    }
    match result {
        // The edits were made to the text that the file has, so there is no other one to choose.
        Ok(loaded) if edited && !is_old && holds(s, &loaded) => {
            if let Some(next) = next {
                edits::leave_or_run(s, tx, next);
            }
        }
        Ok(_) if edited => edits::raise(s, Prompt::Changed(next)),
        Ok(loaded) => {
            s.reload_shown(loaded);
            // There are no edits left to ask about.
            let next = edits::drop_prompts(s).or(next);
            if is_old && next != Some(Next::Quit) {
                read(s, tx, path, Purpose::Reload(next));
            } else if let Some(next) = next {
                edits::leave_or_run(s, tx, next);
            }
        }
        Err(failure) => {
            s.report(Message::OpenFailed, &failure.error);
            if s.doc.as_ref().is_some_and(Document::is_dirty) {
                edits::raise(s, Prompt::Changed(next));
            } else if let Some(next) = next {
                edits::leave_or_run(s, tx, next);
            }
        }
    }
}

/// Whether the shown document last saw the file with this text.
fn holds(s: &State, loaded: &Loaded) -> bool {
    s.doc
        .as_ref()
        .is_some_and(|doc| doc.holds(&loaded.text, loaded.has_bom))
}
