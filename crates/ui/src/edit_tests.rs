//! Headless tests of the document's modes, the source editor, saving, and the prompts about unsaved
//! edits and changes on disk.

use super::tests::helpers::{click, env, opened, primary, settle};
use super::*;
use crate::changes::*;
use crate::dialog::Next;
use crate::dialog::{Answer, Prompt};
use crate::document::undo::Way;
use nagira_core::history::StepKind;
use nagira_core::open_files;
use nagira_i18n::Message;
use std::fs;

use rune::a11y::{Action, ActionData};
use rune::{Ime, Key, KeyEvent, Mods, PopupEntry, Runtime};

/// A Markdown file with `bytes` in a folder unique to `name`.
fn scratch_file(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nagira-edit-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch folder");
    let path = dir.join("doc.md");
    fs::write(&path, bytes).expect("write");
    open_files::resolve(&path)
}

/// The primary-modifier chord `key` with Shift held, such as Ctrl+Shift+2.
fn primary_shift(key: char) -> KeyEvent {
    let mut ev = primary(key);
    ev.mods.shift = true;
    ev
}

/// Presses a shortcut the way the app's key handler sees it: a key no focused element took. The
/// headless runtime has no app key handler, so the handler runs directly with the runtime's `Tx`.
fn press(rt: &mut Runtime<State>, ev: KeyEvent) {
    rt.update(move |s, tx| {
        key(s, &ev, tx);
    });
    rt.frame(0.0);
}

/// A key that types `text`.
fn typed(text: &str) -> KeyEvent {
    KeyEvent {
        key: Key::Text(text.into()),
        mods: Mods::default(),
    }
}

/// The Enter key.
fn enter() -> KeyEvent {
    KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    }
}

/// A runtime showing `path` in Source Edit, with the editor focused and the caret at `caret`.
fn editing(path: &Path, caret: Option<usize>) -> Runtime<State> {
    let mut rt = Runtime::new(opened(path), view, (900.0, 700.0), env());
    rt.frame(0.0);
    press(&mut rt, primary_shift('2'));
    settle(&mut rt);
    if let Some(caret) = caret {
        doc_mut(&mut rt).set_caret(caret);
    }
    rt
}

fn doc(rt: &Runtime<State>) -> &Document {
    rt.state.doc.as_ref().expect("a document is shown")
}

fn doc_mut(rt: &mut Runtime<State>) -> &mut Document {
    rt.state.doc.as_mut().expect("a document is shown")
}

fn text_of(rt: &Runtime<State>) -> String {
    doc(rt).text().to_owned()
}

fn shows_text(rt: &Runtime<State>, content: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(content))
}

/// The change the watcher would report for `path` as it is now.
fn disk_change(path: &Path) -> Change {
    Change::Read {
        path: path.to_path_buf(),
        loaded: load_file(path).expect("loads"),
    }
}

/// Applies the watcher's pending change through the runtime, as the app's poll does, and reports
/// whether the view must be redrawn.
fn poll_changes(rt: &mut Runtime<State>) -> bool {
    let mut redraw = false;
    rt.update(|s, _| redraw = apply_pending(s));
    redraw
}
#[test]
fn the_mode_shortcuts_choose_read_and_source_and_leave_the_unbuilt_edit_mode_alone() {
    let file = scratch_file("shortcuts", b"# Title\n");
    let mut rt = Runtime::new(opened(&file), view, (900.0, 700.0), env());
    rt.frame(0.0);
    press(&mut rt, primary_shift('2'));
    rt.frame(0.0);
    assert_eq!(rt.state.mode, Mode::Source);
    press(&mut rt, primary_shift('3'));
    rt.frame(0.0);
    let expected = if cfg!(feature = "edit-mode") {
        Mode::Edit
    } else {
        Mode::Source
    };
    assert_eq!(rt.state.mode, expected, "Edit (WYSIWYG) is not finished");
    press(&mut rt, primary_shift('1'));
    rt.frame(0.0);
    assert_eq!(rt.state.mode, Mode::Read);
}

#[test]
fn the_mode_menu_checks_the_current_mode_and_greys_out_edit() {
    let file = scratch_file("menu", b"# Title\n");
    let mut rt = Runtime::new(opened(&file), view, (900.0, 700.0), env());
    rt.frame(0.0);
    click(&mut rt, "mode-button");
    let menu = rt.popup_menu().expect("the mode button opens the menu");
    let items: Vec<(&str, bool, bool)> = menu
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            PopupEntry::Item(item) => Some((item.id(), item.checked, item.enabled)),
            _ => None,
        })
        .collect();
    assert_eq!(
        items,
        [
            ("mode-read", true, true),
            ("mode-source", false, true),
            ("mode-edit", false, cfg!(feature = "edit-mode")),
        ]
    );
    rt.resolve_popup(Some("mode-source"))
        .expect("Source Edit can be picked");
    rt.frame(0.0);
    assert_eq!(rt.state.mode, Mode::Source);
}

#[test]
fn source_edit_shows_the_text_in_an_editor() {
    let file = scratch_file("editor", b"# Title\n\nbody\n");
    let rt = editing(&file, None);
    assert!(rt.find(source::EDITOR_KEY).is_some());
    assert!(
        !shows_text(&rt, "body"),
        "the source shows Markdown, not the page"
    );
}

#[test]
fn typing_and_ctrl_s_save_the_bytes_exactly() {
    let original: &[u8] = b"# Title\r\n\r\nbody\r\n";
    let file = scratch_file("save", original);
    let mut rt = editing(&file, Some(original.len()));
    rt.key(typed("x"));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "# Title\r\n\r\nbody\r\nx");
    assert!(doc(&rt).is_dirty());
    assert!(rt.find("doc-toolbar").is_some());
    assert!(shows_text(&rt, "Unsaved changes"));
    press(&mut rt, primary('s'));
    rt.frame(0.0);
    assert_eq!(fs::read(&file).expect("reads"), b"# Title\r\n\r\nbody\r\nx");
    assert!(!doc(&rt).is_dirty());
}

#[test]
fn enter_in_a_crlf_document_writes_crlf() {
    let file = scratch_file("enter", b"a\r\nb\r\n");
    let mut rt = editing(&file, Some(1));
    rt.key(enter());
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "a\r\n\r\nb\r\n");
    press(&mut rt, primary('s'));
    rt.frame(0.0);
    assert_eq!(fs::read(&file).expect("reads"), b"a\r\n\r\nb\r\n");
}

#[test]
fn pasted_text_takes_the_documents_line_breaks() {
    let file = scratch_file("paste", b"a\r\nb");
    let mut rt = editing(&file, Some(1));
    rt.paste("x\ny");
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "ax\r\ny\r\nb");
}

#[test]
fn ctrl_z_undoes_an_edit_back_to_the_saved_text() {
    let file = scratch_file("undo", b"one\r\n");
    let mut rt = editing(&file, Some(3));
    rt.key(typed("x"));
    rt.frame(0.0);
    hit(&mut rt, primary('z'));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "one\r\n");
    assert!(!doc(&rt).is_dirty());
}

#[test]
fn read_shows_the_edited_text_once_the_mode_changes_back() {
    let file = scratch_file("read-after", b"# Title\n\nbody\n");
    let mut rt = editing(&file, Some("# Title\n\nbody".len()));
    rt.key(typed(" more"));
    rt.frame(0.0);
    press(&mut rt, primary_shift('1'));
    settle(&mut rt);
    assert!(shows_text(&rt, "body more"));
    assert!(!shows_text(&rt, "body"));
}

#[test]
fn leaving_unsaved_edits_asks_first_and_cancel_keeps_them() {
    let file = scratch_file("ask", b"# A\n");
    let other = scratch_file("ask-other", b"# B\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    rt.frame(0.0);
    rt.drop_files(vec![other.clone()], Some((400.0, 300.0)));
    settle(&mut rt);
    assert_eq!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Unsaved(Next::Open(other))))
    );
    assert_eq!(rt.state.shown_path(), Some(file.as_path()));
    click(&mut rt, "prompt-Cancel");
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(text_of(&rt), "# A\nx");
}

#[test]
fn discard_then_opens_the_other_file_and_keeps_the_old_file_as_it_was() {
    let file = scratch_file("discard", b"# A\n");
    let other = scratch_file("discard-other", b"# B\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    rt.frame(0.0);
    rt.drop_files(vec![other.clone()], Some((400.0, 300.0)));
    settle(&mut rt);
    click(&mut rt, "prompt-Discard");
    settle(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(other.as_path()));
    assert_eq!(fs::read(&file).expect("reads"), b"# A\n");
}

#[test]
fn save_then_opens_the_other_file_and_writes_the_edits() {
    let file = scratch_file("save-then", b"# A\n");
    let other = scratch_file("save-then-other", b"# B\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    rt.frame(0.0);
    rt.drop_files(vec![other.clone()], Some((400.0, 300.0)));
    settle(&mut rt);
    click(&mut rt, "prompt-Save");
    settle(&mut rt);
    assert_eq!(fs::read(&file).expect("reads"), b"# A\nx");
    assert_eq!(rt.state.shown_path(), Some(other.as_path()));
}

#[test]
fn pressing_the_shown_file_again_keeps_its_unsaved_edits() {
    let file = scratch_file("same", b"# A\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    rt.frame(0.0);
    click(&mut rt, "file-0");
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(text_of(&rt), "# A\nx");
}

#[test]
fn a_file_changed_on_disk_while_edited_asks_and_reload_takes_the_disk_text() {
    let file = scratch_file("changed", b"# A\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    rt.frame(0.0);
    fs::write(&file, "# Other\n").expect("write");
    *rt.state.changes.lock().expect("not poisoned") = Some(disk_change(&file));
    assert!(poll_changes(&mut rt));
    assert_eq!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Changed(None))),
        "the edits are kept and the prompt asks"
    );
    assert_eq!(text_of(&rt), "# A\nx");
    rt.frame(0.0);
    click(&mut rt, "prompt-Reload");
    settle(&mut rt);
    assert_eq!(text_of(&rt), "# Other\n");
    assert!(!doc(&rt).is_dirty());
}

#[test]
fn saving_over_a_file_changed_on_disk_asks_before_overwriting() {
    let file = scratch_file("overwrite", b"# A\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    rt.frame(0.0);
    fs::write(&file, "# Other\n").expect("write");
    press(&mut rt, primary('s'));
    rt.frame(0.0);
    assert_eq!(rt.state.dialog, Some(Dialog::Prompt(Prompt::Changed(None))));
    assert_eq!(fs::read(&file).expect("reads"), b"# Other\n");
    click(&mut rt, "prompt-Overwrite");
    settle(&mut rt);
    assert_eq!(fs::read(&file).expect("reads"), b"# A\nx");
}

#[test]
fn a_clean_file_changed_on_disk_is_shown_without_a_prompt() {
    let file = scratch_file("clean-change", b"# A\n");
    let mut rt = editing(&file, None);
    fs::write(&file, "# Other\n").expect("write");
    *rt.state.changes.lock().expect("not poisoned") = Some(disk_change(&file));
    assert!(poll_changes(&mut rt));
    assert_eq!(rt.state.dialog, None);
    assert_eq!(text_of(&rt), "# Other\n");
}

#[test]
fn the_echo_of_a_save_changes_nothing() {
    let file = scratch_file("echo", b"# A\n");
    let mut rt = editing(&file, Some(4));
    rt.key(typed("x"));
    press(&mut rt, primary('s'));
    rt.frame(0.0);
    *rt.state.changes.lock().expect("not poisoned") = Some(disk_change(&file));
    assert!(!poll_changes(&mut rt));
    assert_eq!(rt.state.dialog, None);
    assert_eq!(text_of(&rt), "# A\nx");
}

/// Where the editor's text lies, as `[x, y, width, height]`.
fn editor_rect(rt: &Runtime<State>) -> [f32; 4] {
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(source::EDITOR_KEY))
        .expect("the editor is drawn")
        .rect
}

#[test]
fn dragging_a_selection_moves_it_with_its_crlf_line_breaks() {
    let text = "first\r\nsecond\r\nthird\r\n";
    let path = scratch_file("drag", text.as_bytes());
    let mut rt = editing(&path, None);
    rt.update(|s, _| {
        s.doc
            .as_mut()
            .expect("a document")
            .edit
            .set_selection(0, 15);
    });
    settle(&mut rt);
    let [x, y, _, h] = editor_rect(&rt);
    rt.pointer_down(x + 12.0, y + h / 8.0);
    rt.frame(0.5);
    for step in 1..=4 {
        rt.pointer_move(x + 12.0, y + h * (0.125 + 0.2 * step as f32));
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(x + 12.0, y + h * 0.925);
    settle(&mut rt);
    assert_eq!(text_of(&rt), "third\r\nfirst\r\nsecond\r\n");
    rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
    assert_eq!(text_of(&rt), text);
}

#[test]
fn text_dropped_from_elsewhere_takes_the_documents_line_breaks() {
    let text = "first\r\nsecond\r\n";
    let path = scratch_file("drop", text.as_bytes());
    let mut rt = editing(&path, None);
    let [x, y, _, h] = editor_rect(&rt);
    rt.drop_text("new\nline\r\n", Some((x + 1.0, y + h / 8.0)));
    settle(&mut rt);
    assert_eq!(text_of(&rt), format!("new\r\nline\r\n{text}"));
    rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
    assert_eq!(text_of(&rt), text);
}

#[test]
fn pasting_something_without_text_keeps_the_selection() {
    let path = scratch_file("paste-empty", b"keep me");
    let mut rt = editing(&path, None);
    doc_mut(&mut rt).edit.set_selection(0, 7);
    let files_only = rune::ClipboardContent::new("").with_files([path.clone()]);
    assert!(!files_only.has_plain());
    rt.paste_content(files_only);
    settle(&mut rt);
    assert_eq!(text_of(&rt), "keep me");
}

#[test]
fn source_edit_opens_at_the_top_and_a_reload_keeps_the_caret() {
    let path = scratch_file("caret", b"one\ntwo\n");
    let mut rt = editing(&path, None);
    assert_eq!(doc(&rt).edit.range(), (0, 0));
    doc_mut(&mut rt).set_caret(5);
    fs::write(&path, "one\ntwo\nthree\n").expect("write");
    rt.state
        .changes
        .lock()
        .expect("lock")
        .replace(disk_change(&path));
    assert!(poll_changes(&mut rt));
    assert_eq!(doc(&rt).edit.range(), (5, 5));
}

#[test]
fn tab_types_a_tab_in_the_editor() {
    let path = scratch_file("tab", b"item");
    let mut rt = editing(&path, Some(0));
    press(
        &mut rt,
        KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        },
    );
    assert_eq!(text_of(&rt), "\titem");
}

#[test]
fn discard_keeps_the_edits_when_the_next_file_cannot_be_opened() {
    let path = scratch_file("discard-fails", b"mine");
    let bad = path.with_file_name("bad.md");
    fs::write(&bad, [0xFF, 0xFE]).expect("write");
    let mut rt = editing(&path, Some(4));
    rt.update(|s, _| s.doc.as_mut().expect("a document").paste("!"));
    rt.update(move |s, tx| {
        edits::leave_or_run(s, tx, Next::Open(bad.clone()));
        edits::answer(s, tx, Answer::Discard);
    });
    assert_eq!(text_of(&rt), "mine!");
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
}

#[test]
fn a_pending_leave_survives_the_file_changing_before_the_save() {
    let path = scratch_file("pending", b"mine");
    let mut rt = editing(&path, Some(4));
    rt.update(|s, _| s.doc.as_mut().expect("a document").paste("!"));
    fs::write(&path, "theirs").expect("write");
    let next = Next::Close(rt.state.files[0].file.path.clone());
    rt.update(move |s, tx| {
        edits::leave_or_run(s, tx, next);
        edits::answer(s, tx, Answer::Save);
    });
    assert!(matches!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Changed(Some(Next::Close(_)))))
    ));
    rt.update(|s, tx| edits::answer(s, tx, Answer::Overwrite));
    assert_eq!(fs::read(&path).expect("reads"), b"mine!");
    assert!(rt.state.files.is_empty(), "the close went ahead");
}

#[test]
fn undoing_every_edit_does_not_hide_that_the_file_changed() {
    let path = scratch_file("stale", b"mine");
    let mut rt = editing(&path, Some(4));
    rt.update(|s, _| s.doc.as_mut().expect("a document").paste("!"));
    fs::write(&path, "theirs").expect("write");
    rt.state
        .changes
        .lock()
        .expect("lock")
        .replace(disk_change(&path));
    poll_changes(&mut rt);
    rt.update(|s, tx| {
        edits::answer(s, tx, Answer::Cancel);
        s.doc.as_mut().expect("a document").undo();
    });
    assert!(doc(&rt).is_dirty());
    rt.update(|s, tx| {
        edits::save(s, tx);
    });
    assert_eq!(rt.state.dialog, Some(Dialog::Prompt(Prompt::Changed(None))));
}

#[test]
fn a_failed_save_is_shown_and_keeps_the_prompt_behind_it() {
    let path = scratch_file("save-fails", b"mine");
    let mut rt = editing(&path, Some(4));
    rt.update(|s, _| s.doc.as_mut().expect("a document").paste("!"));
    let mut permissions = fs::metadata(&path).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions).expect("protect");
    rt.update(|s, tx| {
        edits::leave_or_run(s, tx, Next::Quit);
        edits::answer(s, tx, Answer::Save);
    });
    rt.frame(0.0);
    assert!(rt.find("error-ok").is_some(), "the failure is shown");
    rt.update(|s, _| close_dialog(s));
    assert_eq!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Unsaved(Next::Quit)))
    );
}

#[test]
fn the_file_shown_last_is_the_one_a_restart_shows() {
    let first = scratch_file("recent", b"first");
    let second = first.with_file_name("second.md");
    fs::write(&second, "second").expect("write");
    let second = open_files::resolve(&second);
    let config = first.with_file_name("config");
    let _ = startup(Some(&first), Some(&config), None);
    let mut s = startup(Some(&second), Some(&config), None);
    let index = s.index_of(&first).expect("listed");
    assert!(s.show_index(index));
    s.mark_opened(index);
    let restarted = startup(None, Some(&config), None);
    assert_eq!(restarted.shown_path(), Some(first.as_path()));
}

#[test]
fn two_failures_are_both_shown() {
    let mut s = State::default();
    s.report(Message::OwnFilesFailed, &"first");
    s.report(Message::OpenFailed, &"second");
    s.report(Message::OpenFailed, &"second");
    let shown = |s: &State| match &s.dialog {
        Some(Dialog::Error(failure)) => failure.detail.clone(),
        other => panic!("expected a failure, got {other:?}"),
    };
    assert_eq!(shown(&s), "second");
    close_dialog(&mut s);
    assert_eq!(shown(&s), "first");
    close_dialog(&mut s);
    assert_eq!(s.dialog, None);
}

#[test]
fn a_saved_path_spelled_another_way_is_the_same_file() {
    let path = scratch_file("respelled", b"x");
    let folder = path.parent().expect("folder");
    let respelled = folder.join(".").join("doc.md");
    let mut s = State::default();
    for spelling in [respelled, path.clone()] {
        s.restore(open_files::OpenFile {
            path: spelling,
            opened_at: 1,
        });
    }
    assert_eq!(s.files.len(), 1);
    assert_eq!(s.files[0].file.path, path);
}

/// Edits the document's text as an assistive tool does.
fn assist(rt: &mut Runtime<State>, action: Action, text: &str) {
    let data = Some(ActionData::Value(text.into()));
    assert!(rt.accessibility_action(source::EDITOR_KEY, action, data));
    rt.frame(0.0);
}

/// Saves with Ctrl+S.
fn save(rt: &mut Runtime<State>) {
    press(rt, primary('s'));
    rt.frame(0.0);
}

/// Deletes the text of `range` with the Backspace key.
fn delete(rt: &mut Runtime<State>, range: (usize, usize)) {
    doc_mut(rt).edit.set_selection(range.0, range.1);
    rt.key(KeyEvent {
        key: Key::Backspace,
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

#[test]
fn undo_after_a_save_gives_back_the_files_own_line_ending() {
    let original: &[u8] = b"a\r\nb\nc\r\n";
    let path = scratch_file("undo-saved", original);
    let mut rt = editing(&path, None);
    delete(&mut rt, (3, 5));
    save(&mut rt);
    assert_eq!(fs::read(&path).expect("reads"), b"a\r\nc\r\n");
    hit(&mut rt, primary('z'));
    rt.frame(0.0);
    save(&mut rt);
    assert_eq!(fs::read(&path).expect("reads"), original);
}

fn key_of(key: Key) -> KeyEvent {
    let mods = Mods::default();
    KeyEvent { key, mods }
}

/// Presses a key in the editor, which handles it in the next frame.
fn hit(rt: &mut Runtime<State>, ev: KeyEvent) {
    rt.key(ev);
    rt.frame(0.0);
}

fn steps(rt: &Runtime<State>) -> Vec<StepKind> {
    doc(rt).steps(Way::Undo)
}

#[test]
fn each_edit_in_source_edit_is_one_step() {
    use StepKind::{Deletion, LineBreak, Other, Paste, Typing};
    let original = "one\r\ntwo\nthree\r";
    let path = scratch_file("steps", original.as_bytes());
    let mut rt = editing(&path, Some(3));
    let mut expected = Vec::new();
    let mut texts = vec![original.to_owned()];
    let mut done = |rt: &mut Runtime<State>, kind| {
        rt.frame(0.0);
        expected.insert(0, kind);
        assert_eq!(steps(rt), expected);
        texts.push(text_of(rt));
    };
    hit(&mut rt, typed("x"));
    hit(&mut rt, typed("y"));
    done(&mut rt, Typing);
    hit(&mut rt, enter());
    done(&mut rt, LineBreak);
    rt.paste("p\nq");
    done(&mut rt, Paste);
    press(&mut rt, key_of(Key::Tab));
    done(&mut rt, Typing);
    hit(&mut rt, key_of(Key::Backspace));
    hit(&mut rt, key_of(Key::Backspace));
    done(&mut rt, Deletion);
    hit(&mut rt, key_of(Key::Left));
    hit(&mut rt, key_of(Key::Right));
    hit(&mut rt, key_of(Key::Delete));
    done(&mut rt, Deletion);
    rt.ime(Ime::Commit("日本".into()));
    done(&mut rt, Typing);
    assist(&mut rt, Action::ReplaceSelectedText, "z\nz");
    done(&mut rt, Other);
    for text in texts.iter().rev().skip(1) {
        hit(&mut rt, primary('z'));
        assert_eq!(&text_of(&rt), text);
    }
    for (index, text) in texts.iter().enumerate().skip(1) {
        hit(
            &mut rt,
            if index % 2 == 0 {
                primary('y')
            } else {
                primary_shift('z')
            },
        );
        assert_eq!(&text_of(&rt), text);
    }
}

#[test]
fn a_caret_moved_with_the_keys_or_the_mouse_starts_a_new_step() {
    let path = scratch_file("steps-caret", b"one two");
    let mut rt = editing(&path, Some(7));
    hit(&mut rt, typed("x"));
    hit(&mut rt, key_of(Key::Left));
    hit(&mut rt, typed("y"));
    assert_eq!(steps(&rt).len(), 2);
    let [x, y, ..] = editor_rect(&rt);
    rt.pointer_down(x + 1.0, y + 5.0);
    rt.pointer_up(x + 1.0, y + 5.0);
    rt.frame(0.0);
    hit(&mut rt, typed("z"));
    assert_eq!(text_of(&rt), "zone twoyx");
    assert_eq!(steps(&rt).len(), 3);
    hit(&mut rt, primary('z'));
    assert_eq!(doc(&rt).edit.range(), (0, 0));
    hit(&mut rt, primary('z'));
    assert_eq!(doc(&rt).edit.range(), (7, 7));
}

#[test]
fn an_undo_shows_where_the_text_changed() {
    let text = "line\r\n".repeat(400);
    let path = scratch_file("undo-scroll", text.as_bytes());
    let mut rt = editing(&path, Some(4));
    hit(&mut rt, typed("x"));
    let mods = primary('z').mods;
    hit(
        &mut rt,
        KeyEvent {
            key: Key::End,
            mods,
        },
    );
    settle(&mut rt);
    let far = rt.state.scroll_y;
    assert!(far > 1_000.0, "at the end: {far}");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(text_of(&rt), text);
    assert!(rt.state.scroll_y < 100.0, "{}", rt.state.scroll_y);
}

#[test]
fn read_mode_undoes_nothing() {
    let path = scratch_file("undo-read", b"a");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("b"));
    press(&mut rt, primary_shift('1'));
    press(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "ab");
    press(&mut rt, primary_shift('2'));
    settle(&mut rt);
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "a");
}

#[test]
fn undo_works_while_a_button_has_the_focus() {
    let path = scratch_file("undo-button-focus", b"a");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("b"));
    rt.update(|_, tx| tx.focus("mode-button", false));
    settle(&mut rt);
    press(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "a");
    settle(&mut rt);
    hit(&mut rt, typed("c"));
    assert_eq!(text_of(&rt), "ac", "the text has the focus again");
}

#[test]
fn text_set_by_an_assistive_tool_keeps_the_line_endings() {
    let original = "a\r\nb\r\nc\nd\r\n";
    let path = scratch_file("set-value", original.as_bytes());
    let mut rt = editing(&path, None);
    assist(&mut rt, Action::SetValue, "a\nX\nc\nd\n");
    assert_eq!(text_of(&rt), "a\r\nX\r\nc\nd\r\n");
    hit(&mut rt, primary('z'));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), original);
}

#[test]
fn text_put_in_by_an_assistive_tool_takes_the_documents_line_breaks() {
    let path = scratch_file("replace-selected", b"a\r\nb\r\nc\nd\r\n");
    let mut rt = editing(&path, Some(1));
    assist(&mut rt, Action::ReplaceSelectedText, "p\nq");
    assert_eq!(text_of(&rt), "ap\r\nq\r\nb\r\nc\nd\r\n");
}

#[test]
fn text_set_after_the_document_was_emptied_takes_its_style() {
    let path = scratch_file("emptied", b"a\r\nb\r\n");
    let mut rt = editing(&path, None);
    assist(&mut rt, Action::SetValue, "");
    assist(&mut rt, Action::SetValue, "x\ny\n");
    assert_eq!(text_of(&rt), "x\r\ny\r\n");
}

#[test]
fn a_line_break_after_a_lone_cr_stays_its_own() {
    let path = scratch_file("enter-after-cr", b"a\rb\nc\n");
    let mut rt = editing(&path, Some(2));
    rt.key(enter());
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "a\r\r\nb\nc\n");
}

#[test]
fn the_caret_is_never_left_inside_a_new_line_break() {
    let path = scratch_file("caret-crlf", b"a\rb\rc\nd\r");
    let mut rt = editing(&path, Some(5));
    rt.key(enter());
    rt.key(typed("x"));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "a\rb\rc\r\nx\nd\r");
}

#[test]
fn redo_leaves_the_caret_after_a_new_line_break() {
    let path = scratch_file("redo-caret", b"a\rb\rc\nd\r");
    let mut rt = editing(&path, Some(5));
    rt.key(enter());
    hit(&mut rt, primary('z'));
    rt.frame(0.0);
    doc_mut(&mut rt).redo();
    rt.key(typed("x"));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "a\rb\rc\r\nx\nd\r");
}

#[test]
fn text_set_by_an_assistive_tool_changes_only_what_it_edits() {
    for (original, set, expected) in [
        ("title\r\n\ntext\r\n", "\n\ntext\n", "\r\n\ntext\r\n"),
        // The tool gives back each `\r\r\n` as Rune reads it out.
        ("a\r\r\nb\r\r\n", "a\r\r\nb\r\r\ny", "a\r\r\nb\r\r\ny"),
    ] {
        let path = scratch_file("set-value-mixed", original.as_bytes());
        let mut rt = editing(&path, None);
        assist(&mut rt, Action::SetValue, set);
        assert_eq!(text_of(&rt), expected);
        hit(&mut rt, primary('z'));
        rt.frame(0.0);
        assert_eq!(text_of(&rt), original);
    }
}

#[test]
fn putting_in_the_same_text_leaves_the_edit_before_it_alone() {
    let original = "word\r\nb\nc\r\n";
    let path = scratch_file("same-text", original.as_bytes());
    let mut rt = editing(&path, None);
    delete(&mut rt, (6, 8));
    hit(&mut rt, primary('z'));
    rt.frame(0.0);
    doc_mut(&mut rt).edit.set_selection(0, 4);
    rt.paste("word");
    rt.frame(0.0);
    assert_eq!(text_of(&rt), original);
    doc_mut(&mut rt).redo();
    assert_eq!(text_of(&rt), "word\r\nc\r\n");
}

#[test]
fn text_dropped_after_a_lone_cr_starts_its_own_line() {
    let mut doc = Document::from_text("a\rb\nc\n", false);
    doc.set_caret(2);
    doc.edit.insert("\nq");
    // As Rune leaves a drop: the dropped text is selected.
    doc.edit.set_selection(2, 4);
    doc.repair_drop();
    assert_eq!(doc.text(), "a\r\r\nqb\nc\n");
}

#[test]
fn redo_after_a_drop_that_moved_nothing_changes_nothing() {
    let original = "a\r\n\r\nb";
    let mut doc = Document::from_text(original, false);
    // The empty line, put just before itself.
    doc.edit.set_selection(3, 5);
    doc.edit.drag_selection_to(1, false);
    doc.repair_drop();
    assert_eq!(doc.text(), original);
    doc.redo();
    assert_eq!(doc.text(), original);
}

#[test]
fn a_save_writes_the_text_as_it_is() {
    let mut doc = Document::from_text("a\r\nb\r\n", false);
    doc.set_caret(1);
    doc.edit.insert("\nx");
    doc.record(StepKind::Typing);
    let (text, caret) = (doc.text().to_owned(), doc.edit.range());
    let steps = doc.steps(Way::Undo);
    let write = doc.start_save();
    assert_eq!(write.text, text);
    assert_eq!(doc.text(), text);
    assert_eq!(doc.edit.range(), caret);
    assert_eq!(doc.steps(Way::Undo), steps);
}

#[test]
fn line_breaks_from_an_input_method_take_the_documents_style() {
    let path = scratch_file("ime", b"one\r\ntwo\r\n");
    let mut rt = editing(&path, Some(3));
    rt.ime(Ime::Commit("x\ny".into()));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "onex\r\ny\r\ntwo\r\n");
    hit(&mut rt, primary('z'));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "one\r\ntwo\r\n", "one undo takes it all back");
}

#[test]
fn a_typed_line_break_in_a_mixed_file_leaves_the_old_breaks_alone() {
    let path = scratch_file("ime-mixed", b"a\r\nb\r\nc\nd");
    let mut rt = editing(&path, Some(1));
    rt.ime(Ime::Commit("\n".into()));
    rt.frame(0.0);
    assert_eq!(text_of(&rt), "a\r\n\r\nb\r\nc\nd");
}

#[test]
fn a_line_break_typed_after_a_lone_cr_is_a_new_line() {
    for (name, bytes, expected) in [
        ("ime-cr", &b"a\rb"[..], "a\r\rb"),
        ("ime-lone-cr", b"a\rb\r\nc\r\n", "a\r\r\nb\r\nc\r\n"),
    ] {
        let path = scratch_file(name, bytes);
        let mut rt = editing(&path, Some(2));
        rt.ime(Ime::Commit("\n".into()));
        rt.frame(0.0);
        assert_eq!(text_of(&rt), expected);
    }
}
