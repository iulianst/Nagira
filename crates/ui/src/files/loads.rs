//! Documents that are read on the file worker: asking for one, and taking it when it arrives.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nagira_i18n::Message;
use rune::Tx;

use super::{Loaded, show_opened};
use crate::dialog::{Next, Prompt};
use crate::io::{Job, LoadFailure};
use crate::{State, edits};

/// The document being read.
#[derive(Clone, Debug)]
pub(crate) struct Pending {
    number: u64,
    pub(super) path: PathBuf,
    /// Whether it reads the shown file again, which choosing that file does not cancel.
    pub(super) reload: bool,
}

/// Makes what was asked for before out of date, and returns the number of what is asked for now.
pub(crate) fn supersede(s: &mut State) -> u64 {
    s.load_number += 1;
    s.loading = s.loading.take().filter(|pending| pending.reload);
    s.load_number
}

/// Drops the reading of the shown file again, if it is under way.
pub(crate) fn stop_reload(s: &mut State) {
    s.loading = s.loading.take().filter(|pending| !pending.reload);
}

/// Why a document is read.
#[derive(Clone, Debug)]
pub(crate) enum Purpose {
    /// To list it, if it is not listed, and show it.
    Show,
    /// To read the shown file again, then do the leave that waits for that, if any.
    Reload(Option<Next>),
}

/// A document asked for and not yet read.
#[derive(Clone, Debug)]
pub(crate) struct LoadRequest {
    pub(crate) path: PathBuf,
    /// Which request this is. Only the latest is applied.
    number: u64,
    /// The text on screen when it was asked for, if it had edits: those the user chose to drop.
    replaced: Option<Arc<str>>,
    purpose: Purpose,
}

/// Asks for the document at `path`. It supersedes any load still under way.
pub(crate) fn request_load(s: &mut State, tx: &mut Tx, path: PathBuf, purpose: Purpose) {
    let number = supersede(s);
    s.loading = Some(Pending {
        number,
        path: path.clone(),
        reload: matches!(purpose, Purpose::Reload(_)),
    });
    let request = LoadRequest {
        path,
        number,
        replaced: s
            .doc
            .as_ref()
            .filter(|doc| doc.is_dirty())
            .map(|doc| doc.text().into()),
        purpose,
    };
    s.submit(tx, Job::Load(request));
}

/// Takes a document that was read, unless a later request or a close has superseded it. Edits made
/// while it was read are not dropped: the user is asked again.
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
    if s.loading.as_ref().map(|pending| pending.number) != Some(request.number) {
        return;
    }
    s.loading = None;
    let edited = s
        .doc
        .as_ref()
        .is_some_and(|doc| doc.is_dirty() && request.replaced.as_deref() != Some(doc.text()));
    let LoadRequest { path, purpose, .. } = request;
    match purpose {
        Purpose::Reload(next) => reloaded(s, tx, &path, next, edited, result),
        Purpose::Show => match result {
            // Asks about the edits, or waits for the save that is writing them.
            Ok(_) if edited && s.shown_path() != Some(path.as_path()) => {
                edits::leave_or_run(s, tx, Next::Open(path));
            }
            Ok(loaded) => show_opened(s, tx, path, loaded),
            Err(failure) => match s.index_of(&path) {
                Some(index) if failure.gone => s.files[index].missing = true,
                _ => s.report(Message::OpenFailed, &failure.error),
            },
        },
    }
}

/// Puts the file read again in place of the shown one, and does the leave that waited for it. A
/// failure is shown and the edits are kept.
fn reloaded(
    s: &mut State,
    tx: &mut Tx,
    path: &Path,
    next: Option<Next>,
    edited: bool,
    result: Result<Loaded, LoadFailure>,
) {
    if s.shown_path() != Some(path) {
        return;
    }
    match result {
        Ok(_) if edited => edits::raise(s, Prompt::Changed(next)),
        Ok(loaded) => {
            s.reload_shown(loaded);
            if let Some(next) = next {
                edits::leave_or_run(s, tx, next);
            }
        }
        Err(failure) => {
            s.report(Message::OpenFailed, &failure.error);
            edits::raise(s, Prompt::Changed(next));
        }
    }
}
