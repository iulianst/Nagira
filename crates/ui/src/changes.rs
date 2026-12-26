//! Changes to the shown file on disk: the watcher reports them and each app poll applies them.

use std::path::{Path, PathBuf};

use crate::State;
use crate::document::Document;
use crate::edits;
use crate::files::{Loaded, load_file};
use crate::io::{self, Io};
use crate::watch::Watch;
use nagira_i18n::Message;
use rune::{Tx, Waker};

/// What the watcher thread found for the shown file, on its way to the UI thread.
#[derive(Debug)]
pub(crate) enum Change {
    /// The file is there and was read again.
    Read { path: PathBuf, loaded: Loaded },
    /// The file is there and cannot be read as a document.
    Unreadable { path: PathBuf, detail: String },
    /// The file is no longer at its path: it was deleted, renamed or moved.
    Gone(PathBuf),
}

/// Starts the file worker, the loading of images, the drawing of formulas and diagrams and the watch on the shown file.
/// The app calls this once, at startup, with its waker, which the colors of code get too. When the file changes, the
/// watcher thread reads and parses it, and wakes the app so [`poll`] applies it.
pub fn setup(s: &mut State, wake: Waker) {
    match Io::spawn(s.done.clone(), wake.clone()) {
        Ok(io) => s.io = io,
        Err(err) => tracing::warn!("file work stays on the UI thread: {err}"),
    }
    s.images.start(wake.clone());
    s.colors.start(wake.clone());
    s.formulas.start(wake.clone());
    s.diagrams.start(wake.clone());
    let changes = s.changes.clone();
    let watch = Watch::spawn(move |path| {
        let change = match load_file(path) {
            Ok(loaded) => Change::Read {
                path: path.to_path_buf(),
                loaded,
            },
            Err(_) if !path.exists() => Change::Gone(path.to_path_buf()),
            Err(err) => Change::Unreadable {
                path: path.to_path_buf(),
                detail: err.to_string(),
            },
        };
        if let Ok(mut slot) = changes.lock() {
            *slot = Some(change);
            wake();
        }
    });
    match watch {
        Ok(watch) => {
            watch.target(s.shown_path());
            s.watch = Some(watch);
        }
        Err(err) => tracing::warn!("cannot watch files for changes: {err}"),
    }
}

/// Applies what the file worker, the loading of images, the drawing of formulas and diagrams and the watcher thread have
/// found. Runs on the UI thread at each app poll. The file worker goes first: the watcher may be reporting a write it
/// made. Each poll also starts a frame for the colors of code, whatever has arrived. All rows are built again if the
/// last frame left some of it plain, and when a copy of code has been shown for long enough.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut arrived = s.colors.next_frame()
        | io::apply_arrived(s, tx)
        | s.images.take_arrived()
        | s.formulas.take_arrived()
        | s.formulas.is_time_to_let_go(now)
        | s.copied.is_over(now);
    if s.diagrams.take_arrived() {
        // Else the labels of an old drawing would fade to their colors in the new one.
        tx.instant();
        arrived = true;
    }
    if s.is_composing() && changes_document(s) {
        // The text being composed is an edit too, once it is written.
        s.when_written(tx, |s, _| {
            apply_pending(s);
        });
        return true;
    }
    apply_pending(s) || arrived
}

/// Whether the pending change is one of the shown document. The app's own save is reported too, and
/// changes nothing.
fn changes_document(s: &State) -> bool {
    let Ok(slot) = s.changes.lock() else {
        return false;
    };
    let (path, is_new) = match slot.as_ref() {
        Some(Change::Read { path, loaded }) => {
            let holds = |doc: &Document| doc.holds(&loaded.text, loaded.has_bom);
            (path, !s.doc.as_ref().is_some_and(holds))
        }
        Some(Change::Unreadable { path, .. }) => (path, true),
        Some(Change::Gone(_)) | None => return false,
    };
    is_new && s.shown_path() == Some(path.as_path())
}

/// Takes the pending change, if any, and applies it. A file that was read again is shown when it
/// is the shown file; scroll and zoom are kept, and unsaved edits are never replaced silently. A file
/// that is gone is struck through in the list, and the shown document stays on screen.
pub(crate) fn apply_pending(s: &mut State) -> bool {
    let Some(change) = s.changes.lock().ok().and_then(|mut slot| slot.take()) else {
        return false;
    };
    match change {
        Change::Read { path, loaded } => {
            let marked = set_missing(s, &path, false);
            if s.shown_path() != Some(path.as_path()) {
                return marked;
            }
            edits::apply_disk(s, loaded) || marked
        }
        Change::Unreadable { path, detail } => {
            let shown = s.shown_path() == Some(path.as_path());
            if shown {
                s.report(Message::OpenFailed, &detail);
            }
            set_missing(s, &path, false) || shown
        }
        Change::Gone(path) => set_missing(s, &path, true),
    }
}

/// Marks the listed file at `path` missing or present. Returns whether its mark changed.
pub(crate) fn set_missing(s: &mut State, path: &Path, missing: bool) -> bool {
    match s.files.iter_mut().find(|listed| listed.file.path == path) {
        Some(listed) if listed.missing != missing => {
            listed.missing = missing;
            true
        }
        _ => false,
    }
}

/// Points the watcher at the shown file, after the shown file changes.
pub(crate) fn watch_shown(s: &State) {
    if let Some(watch) = &s.watch {
        watch.target(s.shown_path());
    }
}
