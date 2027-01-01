//! Changes to the shown file on disk: the watcher has the file worker look at it, and each app poll applies what was
//! found.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::State;
use crate::files::LoadRequest;
use crate::io::{self, Io, Job, Lines};
use crate::watch::{Look, Watch};
use rune::{Tx, Waker};

/// Starts the file worker, the loading of images, the drawing of formulas and diagrams and the watch on the shown file.
/// The app calls this once, at startup, with its waker, which the colors of code get too. When the file changes, the
/// worker reads and parses it, and wakes the app so [`poll`] applies it.
pub fn setup(s: &mut State, wake: Waker) {
    let lines = Arc::new(Lines::new(s.done.clone(), wake.clone()));
    s.io = Io::Threads(lines.clone());
    s.images.start(wake.clone());
    s.colors.start(wake.clone());
    s.formulas.start(wake.clone());
    s.diagrams.start(wake);
    let watch = Watch::spawn(move |path, look| {
        lines.add(Job::Load(LoadRequest::look_of(path.to_path_buf(), look)));
    });
    match watch {
        Ok(watch) => {
            watch.target(s.shown_path());
            s.watch = Some(watch);
        }
        Err(err) => tracing::warn!("cannot watch files for changes: {err}"),
    }
}

/// Applies what the file worker, the loading of images and the drawing of formulas and diagrams have found. Runs on the
/// UI thread at each app poll. Each poll also starts a frame for the colors of code, whatever has arrived. All rows are
/// built again if the last frame left some of it plain, and when a copy of code has been shown for long enough.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut arrived = s.colors.next_frame()
        | io::apply_arrived(s, tx)
        | s.images.take_arrived()
        | s.formulas.take_arrived()
        | s.formulas.is_time_to_let_go(now)
        | s.copied.is_over(now);
    s.diagrams.leave_open(s.diagram_owner());
    let has_drawing = s.diagrams.take_arrived(now);
    if let Some(left) = s.diagrams.pause_left(now) {
        tx.wake_after(Duration::from_secs_f64(left));
    }
    if has_drawing {
        // Else the labels of an old drawing would fade to their colors in the new one.
        tx.instant();
        arrived = true;
    }
    s.follow_part(has_drawing, tx);
    s.take_drawings() || arrived
}

/// Marks the listed file at `path` missing or present.
pub(crate) fn set_missing(s: &mut State, path: &Path, missing: bool) {
    if let Some(listed) = s.files.iter_mut().find(|listed| listed.file.path == path) {
        listed.missing = missing;
    }
}

/// Has the shown file looked at again after a while, if there is a look after `look`.
pub(crate) fn look_again(s: &State, look: Look) {
    let next = next_look(s, look);
    if let (Some(watch), Some(path), Some(next)) = (&s.watch, s.shown_path(), next) {
        watch.look_again(path, next);
    }
}

/// The look after `look`, if there is one.
pub(crate) fn next_look(s: &State, look: Look) -> Option<Look> {
    s.watch.as_ref().and_then(|_| look.next())
}

/// Points the watcher at the shown file, after the shown file changes.
pub(crate) fn watch_shown(s: &State) {
    if let Some(watch) = &s.watch {
        watch.target(s.shown_path());
    }
}
