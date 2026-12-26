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
    let seen = |text: &str, has_bom| Seen::Text {
        text: text.to_owned(),
        has_bom,
    };
    let other = |bytes: &[u8]| Seen::Other(Some(bytes.to_vec()));
    let found = |expected| change_on_disk(&path, &[Arc::new(expected)]);
    let first = Some(seen("first", false));
    assert_eq!(found(seen("first", false)), None);
    assert_eq!(found(seen("first", true)), first);
    assert_eq!(found(seen("other", false)), first);
    assert_eq!(found(other(b"first")), first);
    let either = [seen("other", false), seen("first", false)].map(Arc::new);
    assert_eq!(change_on_disk(&path, &either), None);
    fs::write(&path, [0xff]).expect("write");
    assert_eq!(found(seen("first", false)), Some(other(&[0xff])));
    assert_eq!(found(other(&[0xff])), None);
    assert_eq!(found(other(&[0xfe])), Some(other(&[0xff])));
    fs::remove_file(&path).expect("remove");
    assert_eq!(found(seen("first", false)), None);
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
            expected: Vec::new(),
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
