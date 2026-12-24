//! File work off the UI thread. One worker does the jobs in the order they are asked for, so a load
//! sees the save asked for before it, and the app applies what each job found at its next poll.
//! Until [`crate::setup`] starts the worker, a job runs where it is asked for.

use std::collections::VecDeque;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use nagira_core::file_modes::{self, FileModes};
use nagira_core::open_files::{self, OpenFile};
use nagira_core::settings::{self, Settings};
use nagira_core::{CoreError, Source, is_same_file, save};
use nagira_i18n::Message;
use rune::{FileHandle, Tx, Waker};

use crate::dialog::Next;
use crate::document::Write;
use crate::edits::SaveEnd;
use crate::files::{self, LoadRequest, Loaded, load_file};
use crate::{FILES, PATHS, State, edits, picker};

/// How long quitting waits for the writes still to be done, so a folder that does not answer
/// cannot keep the app open.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

/// The results waiting for the UI thread, oldest first.
pub(crate) type Inbox = Arc<Mutex<VecDeque<Done>>>;

/// Work on a file.
#[derive(Debug)]
pub(crate) enum Job {
    /// Find the one name a file the user picked is listed under. `number` tells whether something
    /// else was asked for since.
    Resolve { path: PathBuf, number: u64 },
    /// Read a document.
    Load(LoadRequest),
    /// Read a document the system's picker handed over.
    Pick { handle: FileHandle, number: u64 },
    /// Write a document's edits.
    Save {
        path: PathBuf,
        write: Write,
        /// Write even when the file is not the one the document last saw.
        overwrite: bool,
    },
    /// Write the settings file.
    Settings { path: PathBuf, settings: Settings },
    /// Write the list of open files.
    List { path: PathBuf, files: Vec<OpenFile> },
    /// Write the modes of the files.
    Modes { path: PathBuf, modes: FileModes },
    /// Answer once every earlier job is done.
    Flush(Sender<()>),
}

impl Job {
    /// What the job answers when it cannot be done at all. A flush has no answer.
    fn failed(&self) -> Option<Done> {
        let cause = || std::io::Error::other("the file worker failed unexpectedly");
        let unread = |path: &Path| CoreError::Read {
            path: path.to_path_buf(),
            source: cause(),
        };
        let unwritten = |path: &Path| CoreError::Write {
            path: path.to_path_buf(),
            source: cause(),
        };
        Some(match self {
            Self::Resolve { path, number } => Done::Resolved {
                path: path.clone(),
                number: *number,
            },
            Self::Pick { handle, number } => Done::Picked {
                number: *number,
                name: handle.name().to_owned(),
                result: Err(unread(Path::new(handle.name()))),
            },
            Self::Load(request) => Done::Loaded {
                request: request.clone(),
                result: Err(LoadFailure {
                    error: unread(&request.path),
                    gone: false,
                }),
            },
            Self::Save {
                path,
                write,
                overwrite,
            } => Done::Saved {
                path: path.clone(),
                // Only a save that was written is asked for its text.
                text: String::new(),
                number: write.number,
                overwrite: *overwrite,
                outcome: Saved::Failed(unwritten(path)),
            },
            Self::Settings { path, .. } | Self::List { path, .. } | Self::Modes { path, .. } => {
                Done::Stored(Err(unwritten(path)))
            }
            Self::Flush(_) => return None,
        })
    }

    fn is_write(&self) -> bool {
        matches!(
            self,
            Self::Save { .. } | Self::Settings { .. } | Self::List { .. } | Self::Modes { .. }
        )
    }
}

/// How a document's save ended.
#[derive(Debug)]
pub(crate) enum Saved {
    Written,
    /// The file changed on disk, so nothing was written.
    Changed,
    Failed(CoreError),
}

/// What a job found, on its way to the UI thread.
#[derive(Debug)]
pub(crate) enum Done {
    Resolved {
        path: PathBuf,
        number: u64,
    },
    Loaded {
        request: LoadRequest,
        result: Result<Loaded, LoadFailure>,
    },
    Picked {
        number: u64,
        name: String,
        result: Result<Loaded, CoreError>,
    },
    Saved {
        path: PathBuf,
        text: String,
        number: u64,
        overwrite: bool,
        outcome: Saved,
    },
    /// The settings or the list of open files were written, or not.
    Stored(Result<(), CoreError>),
}

/// Why a document could not be read.
#[derive(Debug)]
pub(crate) struct LoadFailure {
    pub(crate) error: CoreError,
    /// Whether there is no file at the path.
    pub(crate) gone: bool,
}

/// Where jobs are done.
#[derive(Clone, Debug, Default)]
pub(crate) enum Io {
    /// Where they are asked for.
    #[default]
    Inline,
    /// On the worker thread. `writes` counts the writes it has not done yet.
    Worker {
        jobs: Sender<Job>,
        writes: Arc<AtomicUsize>,
    },
    /// Nowhere until a test runs them.
    #[cfg(test)]
    Held(Arc<Mutex<Vec<Job>>>),
}

impl Io {
    /// Starts the worker. It puts each result in `inbox` and wakes the app.
    pub(crate) fn spawn(inbox: Inbox, wake: Waker) -> std::io::Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        let writes = Arc::new(AtomicUsize::new(0));
        let unwritten = writes.clone();
        thread::Builder::new()
            .name("nagira-io".to_owned())
            .spawn(move || {
                for job in queue {
                    let is_write = job.is_write();
                    let done = guarded(job, run);
                    if is_write {
                        unwritten.fetch_sub(1, Ordering::SeqCst);
                    }
                    if let Some(done) = done
                        && let Ok(mut inbox) = inbox.lock()
                    {
                        inbox.push_back(done);
                        wake();
                    }
                }
            })?;
        Ok(Self::Worker { jobs, writes })
    }

    /// Returns once the writes asked for so far are done, or after [`FLUSH_TIMEOUT`].
    pub(crate) fn flush(&self) {
        // Held jobs stand for a worker that has not got to them yet: it does them first.
        #[cfg(test)]
        if let Self::Held(held) = self {
            let jobs = std::mem::take(&mut *held.lock().expect("held jobs"));
            for job in jobs {
                drop(run(job));
            }
        }
        // With nothing to write, a read that does not answer is not worth waiting for.
        if let Self::Worker { jobs, writes } = self
            && writes.load(Ordering::SeqCst) > 0
        {
            let (done, wait) = mpsc::channel();
            if jobs.send(Job::Flush(done)).is_ok() && wait.recv_timeout(FLUSH_TIMEOUT).is_err() {
                tracing::warn!("quitting with file writes unfinished");
            }
        }
    }

    /// Passes `job` on to be done elsewhere, or gives it back to be done here.
    fn take(&self, job: Job) -> Option<Job> {
        match self {
            Self::Inline => Some(job),
            Self::Worker { jobs, writes } => {
                let is_write = job.is_write();
                if is_write {
                    writes.fetch_add(1, Ordering::SeqCst);
                }
                let unsent = jobs.send(job).err().map(|unsent| unsent.0);
                if unsent.is_some() && is_write {
                    writes.fetch_sub(1, Ordering::SeqCst);
                }
                unsent
            }
            #[cfg(test)]
            Self::Held(held) => {
                held.lock().expect("held jobs").push(job);
                None
            }
        }
    }
}

impl State {
    /// Asks for `job`, whose result [`apply`] takes.
    pub(crate) fn submit(&mut self, tx: &mut Tx, job: Job) {
        if let Some(done) = self.io.take(job).and_then(run) {
            apply(self, tx, done);
        }
    }

    /// Asks for one of the app's own files to be written.
    pub(crate) fn store(&mut self, job: Job) {
        if let Some(Done::Stored(Err(err))) = self.io.take(job).and_then(run) {
            self.report(Message::OwnFilesFailed, &err);
        }
    }
}

/// Does `job` with `run`. A panic in it ends that job alone, which answers with a failure, so the
/// worker goes on and nothing waits for an answer that never comes.
fn guarded(job: Job, run: impl FnOnce(Job) -> Option<Done>) -> Option<Done> {
    let failed = job.failed();
    panic::catch_unwind(AssertUnwindSafe(|| run(job))).unwrap_or_else(|_| {
        tracing::error!("a file job panicked");
        failed
    })
}

/// Does `job`. A flush has no result.
fn run(job: Job) -> Option<Done> {
    Some(match job {
        Job::Resolve { path, number } => Done::Resolved {
            path: open_files::resolve(&path),
            number,
        },
        Job::Pick { handle, number } => Done::Picked {
            number,
            name: handle.name().to_owned(),
            result: picker::read(&handle),
        },
        Job::Load(request) => {
            let result = load_file(&request.path).map_err(|error| LoadFailure {
                error,
                gone: !request.path.exists(),
            });
            Done::Loaded { request, result }
        }
        Job::Save {
            path,
            write,
            overwrite,
        } => {
            let outcome = save_document(&path, &write, overwrite);
            Done::Saved {
                path,
                text: write.text,
                number: write.number,
                overwrite,
                outcome,
            }
        }
        Job::Settings { path, settings } => stored(settings::save(&path, &settings)),
        Job::List { path, files } => stored(open_files::save(&path, &files, PATHS)),
        Job::Modes { path, modes } => stored(file_modes::save(&path, &modes, PATHS)),
        Job::Flush(done) => {
            let _ = done.send(());
            return None;
        }
    })
}

/// The result of writing one of the app's own files. A failure is logged here too, for the writes
/// whose result nobody is left to take.
fn stored(result: Result<(), CoreError>) -> Done {
    if let Err(err) = &result {
        tracing::warn!("cannot write the app's own files: {err}");
    }
    Done::Stored(result)
}

fn save_document(path: &Path, write: &Write, overwrite: bool) -> Saved {
    if !overwrite && changed_on_disk(path, &write.expected, write.has_bom) {
        return Saved::Changed;
    }
    match save::write(path, write.has_bom, &write.text, FILES) {
        Ok(()) => Saved::Written,
        Err(err) => Saved::Failed(err),
    }
}

/// Whether the file at `path` no longer holds `text`, with or without a BOM. A file that is gone
/// counts as unchanged, since a save recreates it; one that can't be read counts as changed.
fn changed_on_disk(path: &Path, text: &str, has_bom: bool) -> bool {
    match Source::load(path) {
        Ok(source) => !is_same_file((source.text(), source.has_bom()), (text, has_bom)),
        Err(_) => path.exists(),
    }
}

/// Applies what a job found.
pub(crate) fn apply(s: &mut State, tx: &mut Tx, done: Done) {
    match done {
        Done::Resolved { path, number } => {
            if number == s.load_number {
                edits::leave_or_run(s, tx, Next::Open(path));
            }
        }
        Done::Loaded { request, result } => files::loaded(s, tx, request, result),
        Done::Picked {
            number,
            name,
            result,
        } => picker::picked(s, tx, number, name, result),
        Done::Saved {
            path,
            text,
            number,
            overwrite,
            outcome,
        } => {
            let ended = SaveEnd {
                path,
                text,
                number,
                overwrite,
                outcome,
            };
            edits::saved(s, tx, ended);
        }
        Done::Stored(Ok(())) => {}
        Done::Stored(Err(err)) => s.report(Message::OwnFilesFailed, &err),
    }
}

/// Applies every result that has arrived. Returns whether there was one.
pub(crate) fn apply_arrived(s: &mut State, tx: &mut Tx) -> bool {
    let mut any = false;
    loop {
        // The lock is let go before the result is applied, which may ask for more work.
        let next = s.done.lock().ok().and_then(|mut inbox| inbox.pop_front());
        let Some(done) = next else {
            return any;
        };
        apply(s, tx, done);
        any = true;
    }
}

/// Test support: jobs wait until the test runs them.
#[cfg(test)]
pub(crate) fn hold(s: &mut State) {
    s.io = Io::Held(Arc::default());
}

/// Test support: runs the waiting jobs and applies what they found.
#[cfg(test)]
pub(crate) fn run_held(s: &mut State, tx: &mut Tx) {
    let Io::Held(held) = &s.io else {
        return;
    };
    let jobs = std::mem::take(&mut *held.lock().expect("held jobs"));
    for done in jobs.into_iter().filter_map(run) {
        apply(s, tx, done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nagira-worker-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).expect("scratch folder");
        let path = dir.join("doc.md");
        fs::write(&path, text).expect("write");
        path
    }

    #[test]
    fn a_file_changed_on_disk_is_seen_and_a_missing_one_is_not() {
        let path = scratch("disk", "first");
        assert!(!changed_on_disk(&path, "first", false));
        assert!(changed_on_disk(&path, "first", true));
        assert!(changed_on_disk(&path, "other", false));
        fs::remove_file(&path).expect("remove");
        assert!(!changed_on_disk(&path, "first", false));
    }

    #[test]
    fn the_worker_answers_on_another_thread_and_wakes_the_app() {
        let path = scratch("answers", "a");
        let inbox = Inbox::default();
        let (woken, wake) = mpsc::channel();
        let caller = thread::current().id();
        let io = Io::spawn(
            inbox.clone(),
            Arc::new(move || {
                let _ = woken.send(thread::current().id());
            }),
        )
        .expect("a worker");
        let job = Job::Resolve { path, number: 0 };
        assert!(io.take(job).is_none(), "passed on");
        let worker = wake.recv_timeout(Duration::from_secs(10)).expect("woken");
        assert_ne!(worker, caller);
        let done = inbox.lock().expect("inbox").pop_front();
        assert!(matches!(done, Some(Done::Resolved { .. })));
    }

    #[test]
    fn a_flush_with_nothing_to_write_does_not_wait_for_the_worker() {
        let (jobs, queue) = mpsc::channel();
        let io = Io::Worker {
            jobs,
            writes: Arc::default(),
        };
        io.flush();
        assert!(queue.try_recv().is_err(), "nothing was asked of the worker");
    }

    #[test]
    fn a_job_that_panics_still_answers_with_its_failure() {
        let path = PathBuf::from("doc.md");
        let save = Job::Save {
            path: path.clone(),
            write: Write {
                text: "a".to_owned(),
                has_bom: false,
                expected: String::new(),
                number: 3,
            },
            overwrite: false,
        };
        let done = guarded(save, |_| panic!("a bug in the job"));
        assert!(matches!(
            done,
            Some(Done::Saved {
                number: 3,
                outcome: Saved::Failed(_),
                ..
            })
        ));
        let list = Job::List {
            path,
            files: Vec::new(),
        };
        let done = guarded(list, |_| panic!("a bug in the job"));
        assert!(matches!(done, Some(Done::Stored(Err(_)))));
    }

    #[test]
    fn a_flush_returns_after_the_writes_asked_for_before_it() {
        let path = scratch("flush", "").with_file_name("list.txt");
        let io = Io::spawn(Inbox::default(), Arc::new(|| {})).expect("a worker");
        let files = vec![OpenFile {
            path: PathBuf::from("a.md"),
            opened_at: 1,
        }];
        let job = Job::List {
            path: path.clone(),
            files,
        };
        assert!(io.take(job).is_none(), "passed on");
        io.flush();
        assert!(path.exists());
    }
}
