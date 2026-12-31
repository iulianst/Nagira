//! The lines of jobs of the file worker. A line does one job at a time and hands in what it found before it takes the
//! next, so the results for a document arrive in the order in which it was read and written. A file that does not answer
//! holds up its own line and, during a save, the other lines of documents and the look-ups.

use std::collections::VecDeque;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rune::Waker;

use super::{Inbox, Job, guarded, run};

/// How many threads read and write documents at the same time.
const MOST_AT_ONCE: usize = 8;

/// What a line is for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Topic {
    /// The document that is listed at this path.
    Document(PathBuf),
    /// Finding files by a name or with the picker.
    Finding,
    /// The app's own files.
    Own,
}

/// The jobs that wait.
#[derive(Debug, Default)]
pub(crate) struct Waiting {
    /// The line that was begun first comes first.
    lines: Vec<Line>,
    /// How many writes are not done yet.
    writes: usize,
}

#[derive(Debug)]
struct Line {
    topic: Topic,
    jobs: VecDeque<Job>,
    /// Whether a thread is at it.
    is_taken: bool,
}

impl Waiting {
    /// Puts `job` into its line. A save goes before the read that waits, which then sees a newer file. So at most one
    /// read waits, at the end, and a later one becomes one with it.
    pub(super) fn put(&mut self, job: Job) {
        self.writes += usize::from(job.is_write());
        let topic = job.topic();
        let Some(line) = self.lines.iter_mut().find(|line| line.topic == topic) else {
            self.lines.push(Line {
                topic,
                jobs: VecDeque::from([job]),
                is_taken: false,
            });
            return;
        };
        let read = match line.jobs.back() {
            Some(Job::Load(_)) => line.jobs.pop_back(),
            _ => None,
        };
        match (read, job) {
            (Some(Job::Load(waiting)), Job::Load(later)) => {
                line.jobs.push_back(Job::Load(waiting.joined(&later)));
            }
            (read, job) => {
                line.jobs.push_back(job);
                line.jobs.extend(read);
            }
        }
    }

    /// Whether no line is left. One stays until what its last job found is handed in.
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Takes a line that no thread is at, if there may be one more.
    fn take_line(&mut self) -> Option<Topic> {
        let is_document = |line: &Line| matches!(line.topic, Topic::Document(_));
        let taken = self.lines.iter().filter(|line| line.is_taken);
        let has_room = taken.filter(|line| is_document(line)).count() < MOST_AT_ONCE;
        let is_free = |line: &&mut Line| !line.is_taken && (has_room || !is_document(line));
        let line = self.lines.iter_mut().find(is_free)?;
        line.is_taken = true;
        Some(line.topic.clone())
    }

    /// Takes the next job of the line for `topic`. An empty line ends.
    fn next(&mut self, topic: &Topic) -> Option<Job> {
        let at = self.lines.iter().position(|line| line.topic == *topic)?;
        let job = self.lines[at].jobs.pop_front();
        if job.is_none() {
            self.lines.remove(at);
        }
        job
    }
}

/// Does the jobs, on threads that end when nothing waits.
pub(crate) struct Lines {
    waiting: Mutex<Waiting>,
    /// Told when a write is done.
    written: Condvar,
    saving: Saving,
    inbox: Inbox,
    wake: Waker,
}

impl fmt::Debug for Lines {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lines").finish_non_exhaustive()
    }
}

impl Lines {
    /// Lines that put each result into `inbox` and wake the app.
    pub(crate) fn new(inbox: Inbox, wake: Waker) -> Self {
        Self {
            waiting: Mutex::default(),
            written: Condvar::new(),
            saving: Saving::default(),
            inbox,
            wake,
        }
    }

    /// Has `job` done after those before it in its line. If no thread can start, this one does the line.
    pub(crate) fn add(self: &Arc<Self>, job: Job) {
        let mut waiting = lock(&self.waiting);
        waiting.put(job);
        let line = waiting.take_line();
        drop(waiting);
        let Some(topic) = line else {
            return;
        };
        let (lines, own) = (Arc::clone(self), topic.clone());
        let thread = thread::Builder::new().name("nagira-io".to_owned());
        if let Err(err) = thread.spawn(move || lines.work(own)) {
            tracing::warn!("file work is done where it is asked for: {err}");
            self.work(topic);
        }
    }

    /// Does the jobs of the line for `topic`, and then those of the lines that wait for a thread.
    fn work(&self, topic: Topic) {
        let mut line = Some(topic);
        while let Some(topic) = line {
            loop {
                // In one step with the end of the line, so that no job is put into one that nobody is at.
                let mut waiting = lock(&self.waiting);
                let Some(job) = waiting.next(&topic) else {
                    line = waiting.take_line();
                    break;
                };
                drop(waiting);
                self.do_job(job);
            }
        }
    }

    fn do_job(&self, job: Job) {
        let is_write = job.is_write();
        let done = guarded(job, |job| run(job, &self.saving));
        lock(&self.inbox).push_back(done);
        (self.wake)();
        if is_write {
            lock(&self.waiting).writes -= 1;
            self.written.notify_all();
        }
    }

    /// Whether no job waits or is being done.
    pub(super) fn is_idle(&self) -> bool {
        lock(&self.waiting).is_empty()
    }

    /// Returns once every write is done, or after `limit`. Reads are not waited for.
    pub(super) fn flush(&self, limit: Duration) {
        let has_writes = |waiting: &mut Waiting| waiting.writes > 0;
        let ended = self
            .written
            .wait_timeout_while(lock(&self.waiting), limit, has_writes);
        if ended.is_ok_and(|(_, wait)| wait.timed_out()) {
            tracing::warn!("quitting with file writes unfinished");
        }
    }
}

/// Keeps the saves of documents apart from each other, and what is read apart from them: a file can be listed under two
/// names, which have a line each.
#[derive(Debug, Default)]
pub(super) struct Saving {
    under_way: Mutex<()>,
    /// Goes up when a save begins and when it ends, so it is odd during one.
    turns: AtomicUsize,
}

/// The save that is under way, until this is dropped.
pub(super) struct Turn<'a> {
    saving: &'a Saving,
    _under_way: MutexGuard<'a, ()>,
}

impl Saving {
    /// Begins a save, once no other is under way.
    pub(super) fn begin(&self) -> Turn<'_> {
        let under_way = lock(&self.under_way);
        self.turns.fetch_add(1, SeqCst);
        Turn {
            saving: self,
            _under_way: under_way,
        }
    }

    /// What `read` finds while no save is under way. During one a file can be half written, and Windows can have none by
    /// its name. It keeps no save waiting: if one begins meanwhile, it reads once more after it.
    pub(super) fn apart<T>(&self, read: impl Fn() -> T) -> T {
        loop {
            let turns = self.turns.load(SeqCst);
            if turns.is_multiple_of(2) {
                let found = read();
                if self.turns.load(SeqCst) == turns {
                    return found;
                }
            }
            drop(lock(&self.under_way));
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.saving.turns.fetch_add(1, SeqCst);
    }
}

/// Takes a lock, also after a panic: what is behind these is whole at any time.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
impl Waiting {
    /// Takes the next job of line `number`, counted around, for a test that does the jobs itself.
    pub(crate) fn take(&mut self, number: usize) -> Option<Job> {
        let at = number.checked_rem(self.lines.len())?;
        let job = self.lines[at].jobs.pop_front();
        if self.lines[at].jobs.is_empty() {
            self.lines.remove(at);
        }
        job
    }

    /// The jobs that wait.
    pub(crate) fn jobs(&self) -> impl Iterator<Item = &Job> {
        self.lines.iter().flat_map(|line| &line.jobs)
    }
}

#[cfg(test)]
mod tests;
