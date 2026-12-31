//! File work off the UI thread. The jobs for one document are done one at a time, so what they find arrives in the order
//! in which the file was read and written, and the app applies it at its next poll. Until [`crate::setup`], a job runs
//! where it is asked for.

#[cfg(test)]
mod held;
mod lines;

use std::collections::VecDeque;
use std::fs;
use std::io::ErrorKind;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nagira_core::file_modes::{self, FileModes};
use nagira_core::open_files::{self, OpenFile};
use nagira_core::settings::{self, Settings};
use nagira_core::{CoreError, Source, is_same_file, save};
use nagira_i18n::Message;
use rune::{FileHandle, Tx};

use crate::dialog::Next;
use crate::document::{Seen, Write};
use crate::edits::SaveEnd;
use crate::files::{self, LoadRequest, Loaded};
use crate::links::open::{self, Followed};
use crate::{FILES, PATHS, State, edits, picker};
#[cfg(test)]
pub(crate) use held::*;
pub(crate) use lines::Lines;
#[cfg(test)]
pub(crate) use lines::Waiting;
use lines::{Saving, Topic, lock};

/// How long quitting waits for the writes still to be done, so a folder that does not answer
/// cannot keep the app open.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

/// The results waiting for the UI thread, oldest first.
pub(crate) type Inbox = Arc<Mutex<VecDeque<Done>>>;

/// Work on a file.
#[derive(Debug)]
pub(crate) enum Job {
    /// Find the one name a file the user picked is listed under. `number` tells whether something
    /// else was asked for since. For a link it also finds what is there.
    Resolve {
        path: PathBuf,
        number: u64,
        followed: Option<Followed>,
    },
    /// Read a document.
    Load(LoadRequest),
    /// Read a document the system's picker handed over.
    Pick { handle: FileHandle, number: u64 },
    /// Write a document's edits.
    Save {
        path: PathBuf,
        write: Write,
        /// Write over the change that the user was asked about.
        overwrite: bool,
    },
    /// Write the settings file.
    Settings { path: PathBuf, settings: Settings },
    /// Write the list of open files.
    List { path: PathBuf, files: Vec<OpenFile> },
    /// Write the modes of the files.
    Modes { path: PathBuf, modes: FileModes },
}

impl Job {
    /// What the job answers when it cannot be done at all.
    pub(crate) fn failed(&self) -> Done {
        let cause = || std::io::Error::other("the file worker failed unexpectedly");
        let unread = |path: &Path| CoreError::Read {
            path: path.to_path_buf(),
            source: cause(),
        };
        let unwritten = |path: &Path| CoreError::Write {
            path: path.to_path_buf(),
            source: cause(),
        };
        match self {
            Self::Resolve {
                path,
                number,
                followed,
            } => Done::Resolved {
                path: path.clone(),
                number: *number,
                // Reading the file then tells what is wrong.
                followed: followed.clone().map(|followed| (followed, FileKind::Plain)),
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
                    is_missing: false,
                    bytes: None,
                }),
            },
            Self::Save {
                path,
                write,
                overwrite,
            } => Done::Saved {
                path: path.clone(),
                number: write.number,
                overwrite: *overwrite,
                outcome: Saved::Failed(unwritten(path)),
            },
            Self::Settings { path, .. } | Self::List { path, .. } | Self::Modes { path, .. } => {
                Done::Stored(Err(unwritten(path)))
            }
        }
    }

    /// The line that the job belongs to.
    fn topic(&self) -> Topic {
        match self {
            Self::Load(LoadRequest { path, .. }) | Self::Save { path, .. } => {
                Topic::Document(path.clone())
            }
            Self::Resolve { .. } | Self::Pick { .. } => Topic::Finding,
            Self::Settings { .. } | Self::List { .. } | Self::Modes { .. } => Topic::Own,
        }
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
    /// The file has something else than expected, so nothing was written.
    Changed(Arc<Seen>),
    Failed(CoreError),
}

/// What a job found, on its way to the UI thread.
#[derive(Debug)]
pub(crate) enum Done {
    Resolved {
        path: PathBuf,
        number: u64,
        followed: Option<(Followed, FileKind)>,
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
        number: u64,
        overwrite: bool,
        outcome: Saved,
    },
    /// The settings or the list of open files were written, or not.
    Stored(Result<(), CoreError>),
}

/// What is at a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FileKind {
    Plain,
    /// Nothing.
    Gone,
    /// A folder, a pipe or a device.
    Other,
}

/// Why a document could not be read.
#[derive(Debug)]
pub(crate) struct LoadFailure {
    pub(crate) error: CoreError,
    /// Whether there is no file at the path.
    pub(crate) gone: bool,
    /// Whether nothing at all is seen there, also since it is being deleted or its folder cannot be looked into. The
    /// list strikes such a file through when it changes.
    pub(crate) is_missing: bool,
    /// What the file has, if that is no text. `None` if it could not be read.
    pub(crate) bytes: Option<Vec<u8>>,
}

impl LoadFailure {
    /// Whether the file has something that is no text.
    pub(crate) fn is_no_text(&self) -> bool {
        self.bytes.is_some()
    }
}

/// Where jobs are done.
#[derive(Clone, Debug, Default)]
pub(crate) enum Io {
    /// Where they are asked for.
    #[default]
    Inline,
    /// On threads of their own.
    Threads(Arc<Lines>),
    /// Nowhere until a test runs them.
    #[cfg(test)]
    Held(Arc<Mutex<Waiting>>),
}

impl Io {
    /// Returns once the writes asked for so far are done, or after [`FLUSH_TIMEOUT`].
    pub(crate) fn flush(&self) {
        match self {
            Self::Inline => {}
            Self::Threads(lines) => lines.flush(FLUSH_TIMEOUT),
            // Held jobs stand for a worker that has not got to them yet: it does them first.
            #[cfg(test)]
            Self::Held(held) => {
                while let Some(job) = lock(held).take(0) {
                    drop(run_here(job));
                }
            }
        }
    }

    /// Whether no job waits or is being done. What the last ones found is in the inbox then.
    fn is_idle(&self) -> bool {
        match self {
            Self::Inline => true,
            Self::Threads(lines) => lines.is_idle(),
            #[cfg(test)]
            Self::Held(held) => lock(held).is_empty(),
        }
    }

    /// Passes `job` on to be done elsewhere, or does it here and returns what it found.
    fn do_job(&self, job: Job) -> Option<Done> {
        match self {
            Self::Inline => return Some(run_here(job)),
            Self::Threads(lines) => lines.add(job),
            #[cfg(test)]
            Self::Held(held) => lock(held).put(job),
        }
        None
    }
}

impl State {
    /// Whether no file is read or written, and all that was found is applied.
    pub(crate) fn is_file_work_done(&self) -> bool {
        // In this order: a job puts what it found into the inbox before its line ends.
        self.io.is_idle() && lock(&self.done).is_empty()
    }

    /// Asks for `job`, whose result [`apply`] takes.
    pub(crate) fn submit(&mut self, tx: &mut Tx, job: Job) {
        if let Some(done) = self.io.do_job(job) {
            lock(&self.done).push_back(done);
            apply_arrived(self, tx);
        }
    }

    /// Asks for one of the app's own files to be written.
    pub(crate) fn store(&mut self, job: Job) {
        if let Some(Done::Stored(Err(err))) = self.io.do_job(job) {
            self.report(Message::OwnFilesFailed, &err);
        }
    }
}

/// Does `job` with `run`. A panic in it ends that job alone, which answers with a failure, so the
/// worker goes on and nothing waits for an answer that never comes.
fn guarded(job: Job, run: impl FnOnce(Job) -> Done) -> Done {
    let failed = job.failed();
    panic::catch_unwind(AssertUnwindSafe(|| run(job))).unwrap_or_else(|_| {
        tracing::error!("a file job panicked");
        failed
    })
}

/// Does `job` where nothing else is done at the same time.
pub(crate) fn run_here(job: Job) -> Done {
    run(job, &Saving::default())
}

/// Does `job`. The save of a document is in `saving` from its look at the file until it has written.
fn run(job: Job, saving: &Saving) -> Done {
    match job {
        Job::Resolve {
            path,
            number,
            followed,
        } => {
            let (path, kind) = saving.apart(|| {
                let path = open_files::resolve(&path);
                let kind = kind_at(&path);
                (path, kind)
            });
            let followed = followed.map(|followed| (followed, kind));
            Done::Resolved {
                path,
                number,
                followed,
            }
        }
        Job::Pick { handle, number } => Done::Picked {
            number,
            name: handle.name().to_owned(),
            result: picker::read(&handle),
        },
        Job::Load(request) => {
            let result = saving.apart(|| {
                read_source(&request.path).map_err(|(error, bytes)| LoadFailure {
                    error,
                    gone: kind_at(&request.path) == FileKind::Gone,
                    is_missing: !request.path.exists(),
                    bytes,
                })
            });
            let result = result.map(|source| files::parsed(&source));
            Done::Loaded { request, result }
        }
        Job::Save {
            path,
            write,
            overwrite,
        } => {
            let saving = saving.begin();
            let outcome = save_document(&path, &write);
            drop(saving);
            Done::Saved {
                path,
                number: write.number,
                overwrite,
                outcome,
            }
        }
        Job::Settings { path, settings } => stored(settings::save(&path, &settings)),
        Job::List { path, files } => stored(open_files::save(&path, &files, PATHS)),
        Job::Modes { path, modes } => stored(file_modes::save(&path, &modes, PATHS)),
    }
}

/// Reads the document at `path`. If it is no text, its bytes come with the error. They are those of the same read:
/// another program can lock or change the file before a second one.
fn read_source(path: &Path) -> Result<Source, (CoreError, Option<Vec<u8>>)> {
    let bytes = fs::read(path).map_err(|source| {
        let path = path.to_path_buf();
        (CoreError::Read { path, source }, None)
    })?;
    if std::str::from_utf8(&bytes).is_err() {
        let path = path.to_path_buf();
        return Err((CoreError::NotUtf8 { path }, Some(bytes)));
    }
    Source::from_bytes(path, bytes).map_err(|error| (error, None))
}

/// What is at `path`. What cannot be looked at counts as a file, and reading it tells why. At a path through a file, or
/// with a name that no file can have, there is nothing.
fn kind_at(path: &Path) -> FileKind {
    match fs::metadata(path).map_err(|err| err.kind()) {
        Ok(found) if !found.is_file() => FileKind::Other,
        Err(ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename) => {
            FileKind::Gone
        }
        _ => FileKind::Plain,
    }
}

/// The result of writing one of the app's own files. A failure is logged here too, for the writes
/// whose result nobody is left to take.
fn stored(result: Result<(), CoreError>) -> Done {
    if let Err(err) = &result {
        tracing::warn!("cannot write the app's own files: {err}");
    }
    Done::Stored(result)
}

fn save_document(path: &Path, write: &Write) -> Saved {
    if let Some(seen) = change_on_disk(path, &write.expected) {
        return Saved::Changed(Arc::new(seen));
    }
    match save::write(path, write.has_bom, &write.text, FILES) {
        Ok(()) => Saved::Written,
        Err(err) => Saved::Failed(err),
    }
}

/// What the file at `path` has, if that is none of what is `expected`. A file that is gone counts as unchanged, since a
/// save recreates it.
fn change_on_disk(path: &Path, expected: &[Arc<Seen>]) -> Option<Seen> {
    let source = match read_source(path) {
        Ok(source) => source,
        Err((_, bytes)) => {
            let seen = Seen::Other(bytes);
            let is_expected = expected.iter().any(|expected| **expected == seen);
            return (path.exists() && !is_expected).then_some(seen);
        }
    };
    let (own, has_own_bom) = (source.text(), source.has_bom());
    let is_expected = expected.iter().any(|expected| {
        matches!(&**expected, Seen::Text { text, has_bom }
            if is_same_file((own, has_own_bom), (text, *has_bom)))
    });
    (!is_expected).then(|| Seen::Text {
        text: own.to_owned(),
        has_bom: has_own_bom,
    })
}

/// Applies what a job found.
pub(crate) fn apply(s: &mut State, tx: &mut Tx, done: Done) {
    match done {
        Done::Resolved {
            path,
            number,
            followed,
        } => {
            if s.request.is_found(number, Some(&path)) {
                match followed {
                    Some((followed, kind)) => open::resolved(s, path, kind, followed),
                    None => s.request.put(Next::Open(path)),
                }
                edits::go_on(s, tx);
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
            number,
            overwrite,
            outcome,
        } => {
            let ended = SaveEnd {
                path,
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

/// Applies the results that have arrived, in their order. One that has to wait until text that is being composed is
/// written holds up those behind it, since they can be about the same file. Returns whether there was one.
pub(crate) fn apply_arrived(s: &mut State, tx: &mut Tx) -> bool {
    let mut any = false;
    loop {
        // The lock is let go before the result is applied, which may ask for more work.
        let next = lock(&s.done).pop_front();
        let Some(done) = next else {
            return any;
        };
        any = true;
        if s.is_composing()
            && matches!(&done, Done::Loaded { request, result } if files::changes_page(s, request, result))
        {
            lock(&s.done).push_front(done);
            s.when_written(tx, |s, tx| {
                apply_arrived(s, tx);
            });
            return any;
        }
        apply(s, tx, done);
    }
}

#[cfg(test)]
mod tests;
