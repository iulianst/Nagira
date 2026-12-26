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
    let job = Job::Resolve {
        path,
        number: 0,
        followed: None,
    };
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
