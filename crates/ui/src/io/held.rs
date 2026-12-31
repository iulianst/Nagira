//! What tests need to do the file work themselves, in an order of their own.

use std::path::Path;
use std::sync::Arc;

use rune::Tx;

use super::lines::lock;
use super::{Done, Io, Job, apply_arrived, run_here};
use crate::State;
use crate::files::{LoadRequest, Loaded};

/// Jobs wait until the test runs them.
pub(crate) fn hold(s: &mut State) {
    s.io = Io::Held(Arc::default());
}

/// What a look at the file at `path` finds now.
pub(crate) fn look(path: &Path) -> Done {
    run_here(Job::Load(LoadRequest::look(path.to_path_buf())))
}

/// What a look at the file at `path` finds if that has `loaded`.
pub(crate) fn look_with(path: &Path, loaded: Loaded) -> Done {
    Done::Loaded {
        request: LoadRequest::look(path.to_path_buf()),
        result: Ok(loaded),
    }
}

/// `done` reaches the app behind what has arrived.
pub(crate) fn arrive(s: &mut State, tx: &mut Tx, done: Done) {
    lock(&s.done).push_back(done);
    apply_arrived(s, tx);
}

/// Runs the waiting jobs and applies what they found.
pub(crate) fn run_held(s: &mut State, tx: &mut Tx) {
    let Io::Held(held) = &s.io else {
        return;
    };
    let mut held = lock(held);
    let jobs: Vec<Job> = std::iter::from_fn(|| held.take(0)).collect();
    drop(held);
    for job in jobs {
        arrive(s, tx, run_here(job));
    }
}

/// Takes the first job of one of the lines, which are counted around.
pub(crate) fn take_held(s: &State, line: usize) -> Option<Job> {
    match &s.io {
        Io::Held(held) => lock(held).take(line),
        Io::Inline | Io::Threads(_) => None,
    }
}

/// Ends the first job of the line that waits longest. What it found is left to the test to apply.
pub(crate) fn end_one_held(s: &State) -> Option<Done> {
    take_held(s, 0).map(run_here)
}
