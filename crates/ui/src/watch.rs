//! Watches the shown file for changes on disk. The OS reports each change; the watcher thread
//! waits until the file has been quiet for a moment, because an editor saves in several steps,
//! and then reports it. The thread blocks on the OS and on its queue, so it uses no CPU while the
//! file is unchanged.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

/// How long the file must stay unchanged before it is reported.
const QUIET: Duration = Duration::from_millis(150);

/// How often a file that cannot be read, or that has no text, is looked at again. The wait doubles each time, so the last look comes about 10
/// seconds after the change.
const MORE_LOOKS: u32 = 5;

/// A look at the watched file: the first after a change, or a later one since that one did not find a text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Look(u32);

impl Look {
    /// The look after this one, unless this is the last.
    pub fn next(self) -> Option<Self> {
        (self.0 < MORE_LOOKS).then_some(Self(self.0 + 1))
    }

    /// How long the file is left alone before it.
    fn wait(self) -> Duration {
        QUIET * 2_u32.pow(self.0)
    }
}

/// Input to the watcher thread: the file to watch from now on, or an event from the OS.
enum Message {
    Target(Option<PathBuf>),
    /// This look at the file, in which the one before found no text.
    Again(PathBuf, Look),
    /// Answered once every earlier message is handled, so a test knows the watch is in place.
    #[cfg(test)]
    Sync(Sender<()>),
    Os(notify::Result<Event>),
}

/// Controls a running watcher thread. Every clone talks to the same thread.
#[derive(Clone, Debug)]
pub struct Watch {
    inbox: Sender<Message>,
}

impl Watch {
    /// Starts the watcher thread. `on_change` runs on that thread with the watched file's path,
    /// once the file has been quiet for [`QUIET`] after its last change, and for each look asked for with
    /// [`Watch::look_again`].
    pub fn spawn(on_change: impl FnMut(&Path, Look) + Send + 'static) -> notify::Result<Self> {
        let (inbox, messages) = mpsc::channel();
        let os_inbox = inbox.clone();
        let backend = notify::recommended_watcher(move |event| {
            let _ = os_inbox.send(Message::Os(event));
        })?;
        thread::spawn(move || run(&messages, backend, on_change));
        Ok(Self { inbox })
    }

    /// Watches `path` from now on, or nothing for `None`. A pending change to the previous file
    /// is dropped.
    pub fn target(&self, path: Option<&Path>) {
        let _ = self
            .inbox
            .send(Message::Target(path.map(Path::to_path_buf)));
    }

    /// Reports the file at `path` once more after a while, for `look`, if it is still watched. A change that comes first
    /// is reported in its place.
    pub fn look_again(&self, path: &Path, look: Look) {
        let _ = self.inbox.send(Message::Again(path.to_path_buf(), look));
    }

    /// Returns once the thread has handled every earlier call.
    #[cfg(test)]
    fn synced(&self) {
        let (done, wait) = mpsc::channel();
        let _ = self.inbox.send(Message::Sync(done));
        let _ = wait.recv();
    }
}

fn run(
    messages: &Receiver<Message>,
    mut backend: RecommendedWatcher,
    mut on_change: impl FnMut(&Path, Look),
) {
    let mut watched: Option<PathBuf> = None;
    let mut waiting: Option<(Instant, Look)> = None;
    let due = |look: Look| Some((Instant::now() + look.wait(), look));
    loop {
        let message = match waiting {
            None => match messages.recv() {
                Ok(message) => message,
                Err(_) => return,
            },
            Some((at, look)) => {
                match messages.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => {
                        waiting = None;
                        if let Some(path) = &watched {
                            on_change(path, look);
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        match message {
            Message::Target(path) => {
                retarget(&mut backend, watched.as_deref(), path.as_deref());
                watched = path;
                waiting = None;
            }
            Message::Again(path, look) => {
                if waiting.is_none() && watched.as_ref() == Some(&path) {
                    waiting = due(look);
                }
            }
            #[cfg(test)]
            Message::Sync(done) => {
                let _ = done.send(());
            }
            Message::Os(Ok(event)) => {
                if let Some(file) = &watched
                    && is_change(&event)
                    && names(&event, file)
                {
                    waiting = due(Look::default());
                }
            }
            Message::Os(Err(err)) => tracing::warn!("watching for changes failed: {err}"),
        }
    }
}

/// Points the OS watch at the folder holding `new` and drops the folder of `old`. The folder is
/// watched rather than the file, because an editor that saves by replacing the file would end a
/// watch on the file itself.
fn retarget(backend: &mut RecommendedWatcher, old: Option<&Path>, new: Option<&Path>) {
    if let Some(dir) = old.map(folder) {
        let _ = backend.unwatch(dir);
    }
    if let Some(dir) = new.map(folder)
        && let Err(err) = backend.watch(dir, RecursiveMode::NonRecursive)
    {
        tracing::warn!("cannot watch {}: {err}", dir.display());
    }
}

/// The folder holding `file`, or `.` for a bare file name.
fn folder(file: &Path) -> &Path {
    match file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Reads have no effect on the file's content, so only creating, changing or removing counts.
fn is_change(event: &Event) -> bool {
    !matches!(event.kind, EventKind::Access(_))
}

/// Whether the event concerns `file`. Only the file's folder is watched, so a matching name is
/// enough. Letter case is ignored: a path can spell a name otherwise than the disk does, and on a
/// file system that tells the two apart the cost is one needless reading.
fn names(event: &Event, file: &Path) -> bool {
    let folded = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    };
    let wanted = folded(file);
    event.paths.iter().any(|path| folded(path) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const WAIT: Duration = Duration::from_secs(10);

    /// An empty folder under the system temp directory, unique to `name`.
    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nagira-watch-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    fn reporting_watch() -> (Watch, Receiver<PathBuf>) {
        let (reports, received) = mpsc::channel();
        let watch = Watch::spawn(move |path, _| {
            let _ = reports.send(path.to_path_buf());
        })
        .expect("watcher starts");
        (watch, received)
    }

    /// Lets reports of the files' creation arrive and drops them: macOS can deliver one for a
    /// write made just before the watch started.
    fn drain(reports: &Receiver<PathBuf>) {
        while reports.recv_timeout(Duration::from_millis(500)).is_ok() {}
    }

    /// Writes `file` and returns the path the watcher reports for it.
    fn write_and_report(file: &Path, reports: &Receiver<PathBuf>) -> PathBuf {
        fs::write(file, "changed").expect("write");
        reports.recv_timeout(WAIT).expect("no change was reported")
    }

    #[test]
    fn a_name_spelled_in_another_case_is_the_same_file() {
        let event = Event::new(EventKind::Any).add_path(PathBuf::from("dir/README.md"));
        assert!(names(&event, Path::new("dir/readme.md")));
        assert!(!names(&event, Path::new("dir/notes.md")));
    }

    #[test]
    fn a_changed_file_is_reported_with_its_path() {
        let dir = scratch_dir("changed");
        let file = dir.join("doc.md");
        fs::write(&file, "one").expect("write");
        let (watch, reports) = reporting_watch();
        watch.target(Some(&file));
        watch.synced();
        assert_eq!(write_and_report(&file, &reports), file);
    }

    #[test]
    fn changes_to_other_files_in_the_folder_are_not_reported() {
        let dir = scratch_dir("other");
        let file = dir.join("doc.md");
        let other = dir.join("notes.md");
        fs::write(&file, "one").expect("write");
        fs::write(&other, "one").expect("write");
        let (watch, reports) = reporting_watch();
        watch.target(Some(&file));
        watch.synced();
        drain(&reports);
        fs::write(&other, "two").expect("write");
        assert!(
            reports.recv_timeout(Duration::from_millis(500)).is_err(),
            "a change to another file was reported"
        );
        assert_eq!(write_and_report(&file, &reports), file);
    }

    #[test]
    fn a_file_no_longer_watched_is_not_reported() {
        let dir = scratch_dir("retarget");
        let old = dir.join("old.md");
        let new = dir.join("new.md");
        fs::write(&old, "one").expect("write");
        fs::write(&new, "one").expect("write");
        let (watch, reports) = reporting_watch();
        watch.target(Some(&old));
        watch.synced();
        assert_eq!(write_and_report(&old, &reports), old);
        watch.target(Some(&new));
        watch.synced();
        drain(&reports);
        fs::write(&old, "two").expect("write");
        assert!(
            reports.recv_timeout(Duration::from_millis(500)).is_err(),
            "the previous file was reported"
        );
        assert_eq!(write_and_report(&new, &reports), new);
    }

    #[test]
    fn a_later_look_is_reported_once_for_the_watched_file_only() {
        let dir = scratch_dir("again");
        let (file, other) = (dir.join("doc.md"), dir.join("other.md"));
        fs::write(&file, "one").expect("write");
        let (reports, received) = mpsc::channel();
        let watch = Watch::spawn(move |path, look| {
            let _ = reports.send((path.to_path_buf(), look));
        });
        let watch = watch.expect("watcher starts");
        watch.target(Some(&file));
        watch.synced();
        while received.recv_timeout(Duration::from_millis(500)).is_ok() {}
        let look = Look::default().next().expect("a second look");
        watch.look_again(&other, look);
        watch.look_again(&file, look);
        assert_eq!(received.recv_timeout(WAIT), Ok((file, look)));
        assert!(received.recv_timeout(Duration::from_secs(1)).is_err());
    }
}
