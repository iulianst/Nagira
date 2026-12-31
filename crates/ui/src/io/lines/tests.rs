//! The lines without a window. A file whose name starts with `slow` does not answer until the test lets it: the thread
//! stops in the waker, before it takes the next job of the line.

use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use nagira_core::open_files::OpenFile;

use super::*;
use crate::document::{Seen, Write};
use crate::files::LoadRequest;
use crate::io::{Done, FileKind, Saved};
use crate::links::open::Followed;
use crate::tests::folder::test_folder;

const LONG: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    fn wait(&self) {
        let is_shut = |is_open: &mut bool| !*is_open;
        drop(self.opened.wait_while(lock(&self.is_open), is_shut));
    }

    fn open(&self) {
        *lock(&self.is_open) = true;
        self.opened.notify_all();
    }
}

struct Rig {
    folder: PathBuf,
    lines: Arc<Lines>,
    /// What was found, in its order.
    results: Receiver<Done>,
    /// Hears of each thread that stops.
    stopped: Receiver<()>,
    gate: Arc<Gate>,
}

impl Rig {
    fn new(name: &str) -> Self {
        let folder = test_folder(name);
        let (inbox, gate) = (Inbox::default(), Arc::new(Gate::default()));
        let (found, results) = mpsc::channel();
        let (stops, stopped) = mpsc::channel();
        let (arrived, shut) = (inbox.clone(), gate.clone());
        let wake = move || {
            let mut arrived = lock(&arrived);
            let mut is_slow = false;
            while let Some(done) = arrived.pop_front() {
                is_slow |=
                    matches!(&done, Done::Loaded { request, .. } if is_slow_file(&request.path));
                let _ = found.send(done);
            }
            drop(arrived);
            if is_slow {
                let _ = stops.send(());
                shut.wait();
            }
        };
        Self {
            folder,
            lines: Arc::new(Lines::new(inbox, Arc::new(wake))),
            results,
            stopped,
            gate,
        }
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.folder.join(name);
        fs::write(&path, text).expect("it writes");
        path
    }

    fn next(&self) -> Done {
        self.results.recv_timeout(LONG).expect("a result")
    }

    /// The text of the next result, which is that of a read.
    fn next_text(&self) -> String {
        match self.next() {
            Done::Loaded { result, .. } => result.expect("it is read").text,
            other => panic!("a read: {other:?}"),
        }
    }

    fn next_save(&self) -> Saved {
        match self.next() {
            Done::Saved { outcome, .. } => outcome,
            other => panic!("a save: {other:?}"),
        }
    }

    /// Waits until a thread has stopped at a slow file.
    fn stops(&self) {
        self.stopped.recv_timeout(LONG).expect("it stops");
    }

    /// Waits until no thread is left, which each have a hold of the lines.
    fn rests(&self) {
        let end = Instant::now() + LONG;
        while Arc::strong_count(&self.lines) > 1 {
            assert!(Instant::now() < end, "a thread is left");
            thread::sleep(Duration::from_millis(1));
        }
        assert!(lock(&self.lines.waiting).lines.is_empty());
        assert_eq!(lock(&self.lines.waiting).writes, 0);
    }
}

fn is_slow_file(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy());
    name.is_some_and(|name| name.starts_with("slow"))
}

fn look(path: &Path) -> Job {
    Job::Load(LoadRequest::look(path.to_path_buf()))
}

fn read(path: &Path, number: u64) -> Job {
    Job::Load(LoadRequest::asked(path.to_path_buf(), number))
}

/// Writes `text` over `old`.
fn save(path: &Path, old: &str, text: &str) -> Job {
    let old = Seen::Text {
        text: old.to_owned(),
        has_bom: false,
    };
    Job::Save {
        path: path.to_path_buf(),
        write: Write {
            text: text.to_owned(),
            has_bom: false,
            expected: vec![Arc::new(old)],
            number: 0,
        },
        overwrite: false,
    }
}

fn list(path: PathBuf) -> Job {
    let files = vec![OpenFile {
        path: PathBuf::from("a.md"),
        opened_at: 1,
    }];
    Job::List { path, files }
}

#[test]
fn a_save_goes_before_the_one_read_that_waits() {
    let path = Path::new("a.md");
    let mut waiting = Waiting::default();
    for job in [
        look(path),
        read(path, 1),
        save(path, "", "first"),
        read(path, 3),
        save(path, "", "second"),
        look(path),
    ] {
        waiting.put(job);
    }
    let texts = [(); 2].map(|()| match waiting.take(0) {
        Some(Job::Save { write, .. }) => write.text,
        other => panic!("a save: {other:?}"),
    });
    assert_eq!(texts, ["first", "second"]);
    let read = format!("{:?}", waiting.take(0));
    assert!(
        read.contains("number: Some(3), look: Some(Look(0))"),
        "{read}"
    );
    assert_eq!(waiting.jobs().count(), 0);
}

#[test]
fn what_is_asked_for_behind_a_read_that_does_not_answer_is_done_when_it_ends() {
    let rig = Rig::new("behind");
    let path = rig.file("slow.md", "a");
    rig.lines.add(look(&path));
    rig.stops();
    rig.lines.add(look(&path));
    rig.lines.add(save(&path, "a", "a1"));
    rig.lines.add(read(&path, 1));
    assert_eq!(rig.next_text(), "a");
    assert!(rig.results.try_recv().is_err(), "the line waits");
    rig.gate.open();
    assert!(matches!(rig.next_save(), Saved::Written));
    assert_eq!(rig.next_text(), "a1", "the read saw what was saved");
    rig.rests();
    assert!(rig.results.try_recv().is_err(), "both reads became one");
}

#[test]
fn a_read_that_does_not_answer_holds_up_nothing_else() {
    let rig = Rig::new("others");
    let (slow, other) = (rig.file("slow.md", "a"), rig.file("b.md", "b"));
    rig.lines.add(look(&slow));
    rig.stops();
    assert_eq!(rig.next_text(), "a");
    let start = Instant::now();
    rig.lines.flush(LONG);
    let own = rig.folder.join("list.txt");
    rig.lines.add(list(own.clone()));
    rig.lines.add(save(&other, "b", "b1"));
    rig.lines.flush(LONG);
    assert!(own.exists());
    assert_eq!(fs::read(&other).expect("it reads"), b"b1");
    rig.lines.add(Job::Resolve {
        path: other,
        number: 1,
        followed: None,
    });
    let found = [(); 3].map(|()| rig.next());
    assert!(
        found
            .iter()
            .any(|done| matches!(done, Done::Resolved { .. }))
    );
    assert!(start.elapsed() < LONG / 2, "no flush ran out of time");
    // A write behind the slow read is waited for, but not for ever.
    rig.lines.add(save(&slow, "a", "a1"));
    rig.lines.flush(Duration::from_millis(20));
    assert_eq!(fs::read(&slow).expect("it reads"), b"a");
    rig.gate.open();
    rig.lines.flush(LONG);
    assert_eq!(fs::read(&slow).expect("it reads"), b"a1");
    rig.rests();
}

#[test]
fn few_threads_read_many_files_that_do_not_answer() {
    let rig = Rig::new("many");
    for number in 0..20 {
        rig.lines
            .add(look(&rig.file(&format!("slow{number}.md"), "a")));
    }
    for _ in 0..MOST_AT_ONCE {
        rig.stops();
    }
    let more = rig.stopped.recv_timeout(Duration::from_millis(200));
    assert!(more.is_err(), "no more at once");
    // One thread for each, and the one of the test.
    assert_eq!(Arc::strong_count(&rig.lines), MOST_AT_ONCE + 1);
    rig.gate.open();
    for _ in 0..20 {
        assert_eq!(rig.next_text(), "a");
    }
    rig.rests();
}

#[test]
fn a_job_that_comes_while_its_line_ends_is_done() {
    let rig = Rig::new("ends");
    let path = rig.file("a.md", "a");
    for _ in 0..2000 {
        rig.lines.add(look(&path));
        assert_eq!(rig.next_text(), "a");
    }
    rig.rests();
}

#[test]
fn a_save_after_one_that_panicked_is_made() {
    let rig = Rig::new("panics");
    let (a, b) = (rig.file("a.md", "a"), rig.file("b.md", "b"));
    let lines = rig.lines.clone();
    let panicked = thread::spawn(move || {
        let _turn = lines.saving.begin();
        panic!("a bug in a save");
    });
    assert!(panicked.join().is_err());
    for path in [&a, &a, &b] {
        let old = fs::read_to_string(path).expect("it reads");
        rig.lines.add(save(path, &old, &format!("{old}1")));
        assert!(matches!(rig.next_save(), Saved::Written));
    }
    rig.rests();
}

#[test]
fn what_is_done_without_a_thread_comes_behind_what_was_found_before() {
    let inbox = Inbox::default();
    lock(&inbox).push_back(Done::Stored(Ok(())));
    let lines = Lines::new(inbox.clone(), Arc::new(|| {}));
    let path = Path::new("not-there.md");
    let mut waiting = lock(&lines.waiting);
    waiting.put(look(path));
    let topic = waiting.take_line().expect("a line");
    drop(waiting);
    lines.work(topic);
    let mut inbox = lock(&inbox);
    assert!(matches!(inbox.pop_front(), Some(Done::Stored(_))));
    assert!(matches!(inbox.pop_front(), Some(Done::Loaded { .. })));
}

#[test]
fn two_saves_of_one_file_by_two_names_do_not_write_over_each_other() {
    let rig = Rig::new("two-names");
    for round in 0..200 {
        let path = rig.file(&format!("a{round}.md"), "old");
        let other = path.with_extension("other.md");
        fs::hard_link(&path, &other).expect("a link");
        rig.lines.add(save(&path, "old", "one"));
        rig.lines.add(save(&other, "old", "two"));
        let ends = [rig.next_save(), rig.next_save()];
        let written = ends.iter().filter(|end| matches!(end, Saved::Written));
        assert_eq!(written.count(), 1, "{ends:?}");
        let is_found = |end: &Saved| matches!(end, Saved::Changed(_));
        assert!(ends.iter().any(is_found), "{ends:?}");
    }
    rig.rests();
}

#[test]
fn a_file_is_read_whole_while_it_is_saved_by_another_name() {
    let rig = Rig::new("whole");
    let path = rig.file("a.md", "");
    let link = path.with_file_name("b.md");
    fs::hard_link(&path, &link).expect("a link");
    // With no other link the save puts a new file in the place of the old one.
    let single = rig.file("c.md", "");
    let spelled = single.with_file_name(if cfg!(windows) { "C.MD" } else { "c.md" });
    for (path, name) in [(path, link), (single, spelled)] {
        let texts = ["a".repeat(60_000), "b".repeat(40_000)];
        fs::write(&path, &texts[0]).expect("it writes");
        let is_whole = |text: String| assert!(texts.contains(&text), "{} bytes", text.len());
        for round in 0..100 {
            let (old, new) = (&texts[round % 2], &texts[(round + 1) % 2]);
            rig.lines.add(save(&path, old, new));
            rig.lines.add(look(&name));
            let mut is_saved = false;
            while !is_saved {
                match rig.next() {
                    Done::Loaded { result, .. } => {
                        is_whole(result.expect("it is read").text);
                        rig.lines.add(look(&name));
                    }
                    Done::Saved { outcome, .. } => {
                        assert!(matches!(outcome, Saved::Written), "{outcome:?}");
                        is_saved = true;
                    }
                    other => panic!("{other:?}"),
                }
            }
            is_whole(rig.next_text());
        }
    }
    rig.rests();
}

#[test]
fn a_read_keeps_no_save_waiting_and_is_made_once_more_after_it() {
    let saving = Saving::default();
    let reads = AtomicUsize::new(0);
    let found = saving.apart(|| {
        let number = reads.fetch_add(1, SeqCst);
        if number == 0 {
            // It would wait for ever if the read had a hold of anything.
            drop(saving.begin());
        }
        number
    });
    assert_eq!(found, 1);
}

#[test]
fn a_file_is_found_while_it_is_saved() {
    let rig = Rig::new("found");
    let path = rig.file("a.md", "0");
    // On Windows also under the name that its folder has for it, however it is asked for.
    let asked = path.with_file_name(if cfg!(windows) { "A.MD" } else { "a.md" });
    let find = || {
        rig.lines.add(Job::Resolve {
            path: asked.clone(),
            number: 0,
            followed: Some(Followed {
                heading: None,
                shown: String::new(),
            }),
        });
    };
    find();
    for round in 0..300 {
        rig.lines
            .add(save(&path, &round.to_string(), &(round + 1).to_string()));
        loop {
            match rig.next() {
                Done::Resolved {
                    path: found,
                    followed,
                    ..
                } => {
                    assert_eq!(found.file_name(), path.file_name(), "{round}");
                    let kind = followed.map(|(_, kind)| kind);
                    assert_eq!(kind, Some(FileKind::Plain), "{round}");
                    find();
                }
                Done::Saved { outcome, .. } => {
                    assert!(matches!(outcome, Saved::Written), "{outcome:?}");
                    break;
                }
                other => panic!("{other:?}"),
            }
        }
    }
    rig.rests();
}

#[test]
fn the_lines_are_idle_only_when_the_last_one_has_ended() {
    let rig = Rig::new("idle");
    assert!(rig.lines.is_idle());
    rig.lines.add(look(&rig.file("slow.md", "a")));
    rig.stops();
    assert_eq!(rig.next_text(), "a");
    assert!(!rig.lines.is_idle(), "its line has not ended");
    rig.gate.open();
    rig.rests();
    assert!(rig.lines.is_idle());
}
