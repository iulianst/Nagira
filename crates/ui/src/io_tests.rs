//! Tests of what happens between asking for file work and its result arriving.

mod bytes;
mod leaving;
mod order;
mod unreadable;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nagira_core::open_files;
use rune::{QuitResponse, Runtime};

use super::tests::helpers::{asked_change, env, opened, settle};
use super::*;
use crate::dialog::{Answer, Dialog, Next, Prompt};
use crate::document::Seen;
use crate::files::drop_open;
use crate::watch::Watch;

/// Two Markdown files, `a.md` and `b.md`, in a folder of their own.
fn two_files(name: &str) -> (PathBuf, PathBuf) {
    let dir = super::tests::folder::test_folder(name);
    let make = |file: &str, text: &str| {
        let path = dir.join(file);
        fs::write(&path, text).expect("write");
        open_files::resolve(&path)
    };
    (make("a.md", "a"), make("b.md", "b"))
}

/// The app showing `path`, with file work waiting until the test runs it.
fn held(path: &Path) -> Runtime<State> {
    let mut rt = Runtime::new(opened(path), view, (900.0, 700.0), env());
    settle(&mut rt);
    io::hold(&mut rt.state);
    rt
}

fn run_jobs(rt: &mut Runtime<State>) {
    rt.update(io::run_held);
}

fn append(rt: &mut Runtime<State>, text: &str) {
    rt.update(|s, _| {
        let doc = s.doc.as_mut().expect("a document");
        doc.set_caret(doc.text().len());
        doc.paste(text);
    });
}

fn text_of(rt: &Runtime<State>) -> &str {
    rt.state.doc.as_ref().expect("a document").text()
}

fn save(rt: &mut Runtime<State>) {
    rt.update(|s, tx| {
        edits::save(s, tx);
    });
}

#[test]
fn a_save_writes_when_the_worker_runs_and_keeps_what_was_typed_meanwhile() {
    let (a, _) = two_files("save");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a", "not on this thread");
    append(&mut rt, "2");
    run_jobs(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
    assert_eq!(text_of(&rt), "a12");
    assert!(rt.state.doc.as_ref().is_some_and(Document::is_dirty));
}

#[test]
fn a_second_save_while_one_is_in_flight_writes_the_newer_text() {
    let (a, _) = two_files("twice");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    append(&mut rt, "2");
    save(&mut rt);
    run_jobs(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a12");
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn the_watcher_seeing_the_save_in_flight_asks_nothing() {
    let (a, _) = two_files("echo");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    append(&mut rt, "2");
    // The worker has written; its answer has not arrived yet.
    rt.update(|s, tx| {
        let loaded = Loaded {
            text: "a1".to_owned(),
            has_bom: false,
            items: Vec::new(),
        };
        io::arrive(s, tx, io::look_with(&a, loaded));
    });
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn quitting_during_a_save_waits_for_it_without_asking() {
    let (a, _) = two_files("quit");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    let mut response = QuitResponse::Quit;
    rt.update(|s, tx| response = quit_request(s, tx));
    assert_eq!(response, QuitResponse::Defer);
    assert_eq!(rt.state.dialog, None);
    run_jobs(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
}

#[test]
fn quitting_from_the_app_leaves_no_write_waiting() {
    let (a, _) = two_files("flush");
    let mut rt = held(&a);
    let config = a.with_file_name("config");
    rt.state.config_dir = Some(config.clone());
    rt.state.save_open_files();
    let list = config.join(OPEN_FILES_FILE);
    assert!(!list.exists(), "still waiting");
    rt.update(|s, tx| edits::leave_or_run(s, tx, Next::Quit));
    assert!(list.exists());
}

#[test]
fn typing_while_another_file_loads_asks_before_it_is_replaced() {
    let (a, b) = two_files("typed");
    let mut rt = held(&a);
    let next = Next::Open(b.clone());
    rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
    assert_eq!(text_of(&rt), "a", "not loaded on this thread");
    append(&mut rt, "1");
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "a1");
    assert_eq!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Unsaved(Next::Open(b))))
    );
}

#[test]
fn the_file_asked_for_last_is_the_one_shown() {
    let (a, b) = two_files("latest");
    let mut rt = held(&a);
    let (there, back) = (Next::Open(b), Next::Open(a.clone()));
    rt.update(move |s, tx| edits::leave_or_run(s, tx, there));
    rt.update(move |s, tx| edits::leave_or_run(s, tx, back));
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(a.as_path()));
    assert_eq!(text_of(&rt), "a");
}

#[test]
fn closing_a_file_that_is_loading_does_not_bring_it_back() {
    let (a, b) = two_files("closed");
    let mut rt = held(&a);
    rt.state.join(b.clone());
    let (show, close) = (Next::Show(b.clone()), Next::Close(b.clone()));
    rt.update(move |s, tx| edits::leave_or_run(s, tx, show));
    rt.update(move |s, tx| edits::leave_or_run(s, tx, close));
    run_jobs(&mut rt);
    assert_eq!(rt.state.index_of(&b), None);
    assert_eq!(rt.state.shown_path(), Some(a.as_path()));
}

fn ask_to_quit(rt: &mut Runtime<State>) -> QuitResponse {
    let mut response = QuitResponse::Quit;
    rt.update(|s, tx| response = quit_request(s, tx));
    response
}

fn leave(rt: &mut Runtime<State>, next: Next) {
    rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
}

fn reply(rt: &mut Runtime<State>, answer: Answer) {
    rt.update(move |s, tx| edits::answer(s, tx, answer));
}

fn unsaved(next: Next) -> Dialog {
    Dialog::Prompt(Prompt::Unsaved(next))
}

/// Another program writes `text` to the shown file, and a look at it ends at once.
fn changed_outside(rt: &mut Runtime<State>, path: &Path, text: &str) {
    fs::write(path, text).expect("write");
    rt.update(|s, tx| is_told(s, tx, path));
}

/// A watch whose looks the test takes itself. All tests have the same one.
fn silent_watch() -> Watch {
    static WATCH: LazyLock<Watch> = LazyLock::new(|| Watch::spawn(|_, _| {}).expect("a watch"));
    WATCH.clone()
}

/// A look at `path` ends before the jobs that wait, and the app takes what it found at its next poll.
fn is_told(s: &mut State, tx: &mut Tx, path: &Path) {
    io::arrive(s, tx, io::look(path));
}

#[test]
fn undoing_during_a_save_leaves_edits_to_ask_about() {
    let (a, _) = two_files("undo");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
    assert_eq!(text_of(&rt), "a");
    assert_eq!(ask_to_quit(&mut rt), QuitResponse::Defer);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
}

#[test]
fn asking_to_quit_again_during_a_save_offers_a_way_out() {
    let (a, _) = two_files("again");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    ask_to_quit(&mut rt);
    assert_eq!(rt.state.dialog, None);
    ask_to_quit(&mut rt);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
}

#[test]
fn a_quit_waiting_for_a_save_is_not_replaced_by_a_click() {
    let (a, b) = two_files("keeps-quit");
    let mut rt = held(&a);
    rt.state.join(b.clone());
    append(&mut rt, "1");
    save(&mut rt);
    ask_to_quit(&mut rt);
    leave(&mut rt, Next::Show(b));
    run_jobs(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(a.as_path()));
}

#[test]
fn going_back_to_the_shown_file_drops_the_switch_waiting_for_a_save() {
    let (a, b) = two_files("back");
    let mut rt = held(&a);
    rt.state.join(b.clone());
    append(&mut rt, "1");
    save(&mut rt);
    leave(&mut rt, Next::Show(b));
    leave(&mut rt, Next::Show(a.clone()));
    run_jobs(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(a.as_path()));
}

#[test]
fn a_file_dropped_before_a_click_does_not_override_it() {
    let (a, b) = two_files("order");
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let c = open_files::resolve(&c);
    let mut rt = held(&a);
    rt.state.join(c.clone());
    rt.update(move |s, tx| drop_open(s, &[b], tx));
    leave(&mut rt, Next::Show(c.clone()));
    run_jobs(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(c.as_path()));
}

#[test]
fn overwriting_during_a_save_ends_saved() {
    let (a, _) = two_files("overwrite");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    changed_outside(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Overwrite);
    run_jobs(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
    assert!(!rt.state.doc.as_ref().is_some_and(Document::is_dirty));
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_dropped_file_does_not_replace_a_waiting_quit_prompt() {
    let (a, b) = two_files("prompt");
    let mut rt = held(&a);
    append(&mut rt, "1");
    rt.update(move |s, tx| drop_open(s, &[b], tx));
    ask_to_quit(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
}

#[test]
fn a_prompt_about_a_replaced_document_goes_with_it() {
    let (a, b) = two_files("replaced");
    let mut rt = held(&a);
    append(&mut rt, "1");
    leave(&mut rt, Next::Open(b));
    reply(&mut rt, Answer::Discard);
    ask_to_quit(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_load_that_finds_edits_being_saved_waits_for_the_save() {
    let (a, b) = two_files("waits");
    let mut rt = held(&a);
    leave(&mut rt, Next::Open(b.clone()));
    append(&mut rt, "1");
    save(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.dialog, None);
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
}

#[test]
fn a_second_save_asked_for_counts_as_saving() {
    let (a, _) = two_files("queued");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    append(&mut rt, "2");
    save(&mut rt);
    assert_eq!(ask_to_quit(&mut rt), QuitResponse::Defer);
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn closing_the_shown_file_keeps_the_file_being_loaded() {
    let (a, b) = two_files("close-shown");
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let c = open_files::resolve(&c);
    let mut rt = held(&a);
    rt.state.join(b);
    rt.state.join(c.clone());
    leave(&mut rt, Next::Show(c.clone()));
    leave(&mut rt, Next::Close(a));
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(c.as_path()));
}

#[test]
fn clicking_the_shown_file_does_not_cancel_its_reload() {
    let (a, _) = two_files("reload");
    let mut rt = held(&a);
    append(&mut rt, "1");
    changed_outside(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Reload);
    leave(&mut rt, Next::Show(a.clone()));
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs");
}

#[test]
fn an_undo_never_goes_back_past_a_reload_or_into_another_file() {
    let (a, b) = two_files("undo-files");
    let mut rt = held(&a);
    append(&mut rt, "1");
    assert!(has_undo(&rt));
    changed_outside(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Reload);
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs");
    assert!(!has_undo(&rt), "after a reload");
    append(&mut rt, "2");
    assert!(has_undo(&rt));
    rt.state.join(b.clone());
    leave(&mut rt, Next::Show(b));
    reply(&mut rt, Answer::Discard);
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "b");
    assert!(!has_undo(&rt), "in another file");
}

fn has_undo(rt: &Runtime<State>) -> bool {
    let doc = rt.state.doc.as_ref().expect("a document");
    !doc.recent(crate::document::undo::Way::Undo, 1).is_empty()
}

#[test]
fn a_page_that_is_saved_is_settled() {
    let (a, _) = two_files("settled");
    let mut rt = held(&a);
    assert!(is_settled(&rt.state));
    append(&mut rt, "1");
    assert!(is_settled(&rt.state), "an unsaved edit waits for the user");
    save(&mut rt);
    assert!(!is_settled(&rt.state), "the write waits");
    append(&mut rt, "2");
    save(&mut rt);
    let written = io::end_one_held(&rt.state).expect("the first save");
    assert!(!is_settled(&rt.state), "the write has not arrived");
    rt.update(|s, tx| io::arrive(s, tx, written));
    assert!(!is_settled(&rt.state), "the second write waits");
    run_jobs(&mut rt);
    assert!(is_settled(&rt.state));
    assert_eq!(fs::read(&a).expect("reads"), b"a12");
}

#[test]
fn what_was_found_and_a_file_that_is_awaited_are_not_settled() {
    let (a, b) = two_files("awaited");
    let mut rt = held(&a);
    let found = io::look(&a);
    rt.state.done.lock().expect("the inbox").push_back(found);
    assert!(!is_settled(&rt.state), "what was found is not applied");
    rt.update(|s, tx| {
        io::apply_arrived(s, tx);
    });
    assert!(is_settled(&rt.state));
    leave(&mut rt, Next::Open(b.clone()));
    let read = io::end_one_held(&rt.state).expect("the file");
    assert!(!is_settled(&rt.state), "the file is not shown");
    rt.update(|s, tx| io::arrive(s, tx, read));
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
    assert!(is_settled(&rt.state));
}
