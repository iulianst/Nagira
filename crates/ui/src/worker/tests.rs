use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// The key of a job that panics.
const BROKEN: &str = "broken";

/// How long a test waits for what has to come.
const LONG: Duration = Duration::from_secs(20);

/// The limit where a job has to run into it.
const SHORT: Duration = Duration::from_millis(250);

type Arrived = Vec<(&'static str, u32, Result<u32, Stopped>)>;

/// The keys whose jobs do not end yet.
#[derive(Default)]
struct Gate {
    held: Mutex<HashSet<&'static str>>,
    opened: Condvar,
}

struct Trial {
    worker: Worker<&'static str, u32, u32, Stopped>,
    gate: Arc<Gate>,
    /// The jobs that have begun.
    begun: mpsc::Receiver<(&'static str, u32)>,
    wakes: mpsc::Receiver<()>,
    /// The most jobs that ran at a time.
    most: Arc<AtomicUsize>,
}

/// A worker whose jobs give ten times their look. Those of the keys in `held` wait until they are let go.
fn trial(limit: Duration, held: &[&'static str]) -> Trial {
    trial_with(3, limit, held)
}

/// The same, with at most so many threads that work.
fn trial_with(left_behind: usize, limit: Duration, held: &[&'static str]) -> Trial {
    let gate = Arc::new(Gate {
        held: Mutex::new(held.iter().copied().collect()),
        opened: Condvar::new(),
    });
    let most = Arc::new(AtomicUsize::new(0));
    let (starts, begun) = mpsc::channel();
    let (woken, wakes) = mpsc::channel();
    let work = {
        let (gate, most, running) = (gate.clone(), most.clone(), AtomicUsize::new(0));
        move |key: &&'static str, look: &u32| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            // A test that does not look any more has dropped the other end.
            let _ = starts.send((*key, *look));
            assert_ne!(*key, BROKEN, "as the test wants it");
            let held = lock(&gate.held);
            drop(gate.opened.wait_while(held, |held| held.contains(key)));
            running.fetch_sub(1, Ordering::SeqCst);
            Ok(look * 10)
        }
    };
    let wake = move || {
        let _ = woken.send(());
    };
    let settings = Settings {
        name: "trial",
        stack: 256 * 1024,
        limit,
        left_behind,
    };
    Trial {
        worker: Worker::new(settings, Arc::new(wake), Box::new(work)),
        gate,
        begun,
        wakes,
        most,
    }
}

impl Trial {
    fn begins(&self) -> (&'static str, u32) {
        self.begun.recv_timeout(LONG).expect("a job begins")
    }

    fn let_go(&self, key: &'static str) {
        lock(&self.gate.held).remove(key);
        self.gate.opened.notify_all();
    }

    /// What has arrived after the next wake.
    fn next(&self) -> Arrived {
        self.wakes.recv_timeout(LONG).expect("a job ends");
        self.arrived()
    }

    fn arrived(&self) -> Arrived {
        let arrived = self.worker.arrived().into_iter();
        arrived
            .map(|(job, result)| (job.key, job.look, result))
            .collect()
    }
}

#[test]
fn the_threads_end_when_nothing_is_left() {
    let t = trial(LONG, &[]);
    t.worker.ask("a", 1);
    assert_eq!(t.next(), [("a", 1, Ok(10))]);
    t.worker.ask("b", 2);
    assert_eq!(t.next(), [("b", 2, Ok(20))]);
    t.worker.wait_until_idle();
    t.worker.ask("c", 3);
    assert_eq!(t.next(), [("c", 3, Ok(30))]);
    t.worker.wait_until_idle();
}

#[test]
fn a_slow_job_is_given_up() {
    let t = trial(SHORT, &["slow"]);
    t.worker.ask("slow", 1);
    assert_eq!(t.next(), [("slow", 1, Err(Stopped::TooSlow))]);
    t.worker.ask("next", 1);
    assert_eq!(t.next(), [("next", 1, Ok(10))]);
    t.worker
        .wait_until(|queue| !queue.is_watched && queue.engines == 1);
    t.let_go("slow");
    t.worker.wait_until_idle();
    assert_eq!(t.arrived(), Arrived::new());
}

#[test]
fn a_slow_job_is_not_tried_for_another_look() {
    let t = trial(SHORT, &["slow"]);
    t.worker.ask("slow", 1);
    assert_eq!(t.begins(), ("slow", 1));
    t.worker.ask("slow", 2);
    t.worker.ask("slow", 3);
    assert_eq!(t.next(), [("slow", 1, Err(Stopped::TooSlow))]);
    t.worker.wait_until(|queue| !queue.is_watched);
    t.let_go("slow");
    t.worker.wait_until_idle();
    assert!(t.begun.try_recv().is_err());
}

#[test]
fn three_slow_jobs_hold_up_the_rest() {
    let slow = ["a", "b", "c"];
    let t = trial(SHORT, &slow);
    for key in slow {
        t.worker.ask(key, 1);
        assert_eq!(t.begins(), (key, 1));
        assert_eq!(t.next(), [(key, 1, Err(Stopped::TooSlow))]);
    }
    t.worker.ask("d", 1);
    t.worker.wait_until(|queue| queue.is_held_up);
    t.worker.stop();
    t.worker.wait_until(|queue| !queue.is_watched);
    t.worker.ask("d", 2);
    t.worker.wait_until(|queue| queue.is_held_up);
    assert_eq!(t.worker.waiting(), 1);
    assert!(t.begun.try_recv().is_err());
    t.let_go("b");
    assert_eq!(t.next(), [("d", 2, Ok(20))]);
    t.let_go("a");
    t.let_go("c");
    t.worker.wait_until_idle();
    assert_eq!(t.most.load(Ordering::SeqCst), 3);
}

#[test]
fn a_panic_ends_one_job() {
    let t = trial(LONG, &[]);
    t.worker.ask(BROKEN, 1);
    assert_eq!(t.next(), [(BROKEN, 1, Err(Stopped::Lost))]);
    t.worker.ask("next", 1);
    assert_eq!(t.next(), [("next", 1, Ok(10))]);
    t.worker.wait_until_idle();
}

#[test]
fn the_latest_goes_first() {
    let t = trial(LONG, &["a"]);
    t.worker.ask("a", 1);
    t.begins();
    t.worker.ask("b", 1);
    t.worker.ask("c", 1);
    t.let_go("a");
    assert_eq!([t.begins(), t.begins()], [("c", 1), ("b", 1)]);
}

#[test]
fn the_same_job_is_done_once() {
    let t = trial(LONG, &["a"]);
    t.worker.ask("a", 1);
    t.begins();
    t.worker.ask("b", 1);
    t.worker.ask("b", 2);
    t.worker.ask("b", 1);
    t.let_go("a");
    assert_eq!([t.begins(), t.begins()], [("b", 1), ("b", 2)]);
    t.worker.wait_until_idle();
    assert!(t.begun.try_recv().is_err());
}

#[test]
fn what_is_not_wanted_is_dropped() {
    let t = trial(LONG, &["a"]);
    t.worker.ask("a", 1);
    t.begins();
    t.worker.ask("b", 1);
    t.worker.ask("b", 2);
    let dropped = t.worker.keep(|job| job.look == 2);
    let dropped: Vec<_> = dropped.iter().map(|job| (job.key, job.look)).collect();
    assert_eq!(dropped, [("b", 1)]);
    t.let_go("a");
    assert_eq!(t.begins(), ("b", 2));
    t.worker.wait_until_idle();
    assert!(t.begun.try_recv().is_err());
    assert_eq!(t.arrived(), [("a", 1, Ok(10)), ("b", 2, Ok(20))]);
}

#[test]
fn what_was_stopped_never_arrives() {
    let t = trial(LONG, &["a"]);
    t.worker.ask("a", 1);
    t.begins();
    t.worker.ask("b", 1);
    t.worker.stop();
    t.let_go("a");
    t.worker.wait_until_idle();
    assert_eq!(t.arrived(), Arrived::new());
    assert!(t.begun.try_recv().is_err());
}

#[test]
fn a_slow_job_is_tried_again_after_a_stop() {
    let t = trial(SHORT, &["a"]);
    t.worker.ask("a", 1);
    t.begins();
    t.worker.stop();
    t.worker.ask("a", 1);
    assert_eq!(t.begins(), ("a", 1));
    t.worker.wait_until(|queue| !queue.is_watched);
    assert_eq!(t.arrived(), [("a", 1, Err(Stopped::TooSlow))]);
    t.let_go("a");
    t.worker.wait_until_idle();
    assert_eq!(t.arrived(), Arrived::new());
}

#[test]
fn what_waits_goes_with_the_worker() {
    let t = trial(LONG, &["a"]);
    t.worker.ask("a", 1);
    t.begins();
    t.worker.ask("b", 1);
    drop(t.worker);
    lock(&t.gate.held).clear();
    t.gate.opened.notify_all();
    let begun = t.begun.recv_timeout(LONG);
    assert_eq!(begun, Err(mpsc::RecvTimeoutError::Disconnected));
}

#[test]
fn held_threads_wait_for_the_next_job() {
    let t = trial(LONG, &["a"]);
    t.worker.ask("a", 1);
    t.worker.hold(true);
    t.let_go("a");
    for look in 0..10 {
        assert_eq!(t.next().len(), 1);
        t.worker
            .wait_until(|queue| queue.is_watched && queue.engines == 1);
        t.worker.ask("a", look);
    }
    t.next();
    t.worker.hold(false);
    t.worker.wait_until_idle();
    // One that is not held yet starts no thread.
    t.worker.hold(true);
    t.worker.wait_until_idle();
}

#[test]
fn held_threads_end_with_a_stop_and_with_the_worker() {
    let t = trial(LONG, &[]);
    for _ in 0..2 {
        t.worker.ask("a", 1);
        t.worker.hold(true);
        t.next();
        t.worker.stop();
        t.worker.wait_until_idle();
    }
    t.worker.ask("a", 1);
    t.worker.hold(true);
    t.next();
    let shared = Arc::downgrade(&t.worker.0);
    drop(t.worker);
    let start = std::time::Instant::now();
    while shared.strong_count() > 0 {
        assert!(start.elapsed() < LONG, "a thread stays");
        thread::yield_now();
    }
}

#[test]
fn one_slow_job_holds_up_a_worker_with_one_thread() {
    let t = trial_with(1, SHORT, &["slow"]);
    t.worker.ask("slow", 1);
    t.worker.hold(true);
    assert_eq!(t.next(), [("slow", 1, Err(Stopped::TooSlow))]);
    t.begins();
    t.worker.ask("next", 1);
    t.worker.wait_until_held_up();
    t.let_go("slow");
    assert_eq!(t.next(), [("next", 1, Ok(10))]);
    assert_eq!(t.most.load(Ordering::SeqCst), 1);
}
