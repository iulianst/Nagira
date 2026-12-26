use std::fs;
use std::path::Path;

use nagira_core::file_modes;
use rune::{PopupEntry, Runtime};

use super::*;
use crate::dialog::Next;
use crate::edit_tests::scratch_file;
use crate::files::leave_listed;
use crate::tests::helpers::{click, close_from_menu, config_folder, env, has_text, opened, settle};
use crate::{FILE_MODES_FILE, PATHS, startup, view};

fn run(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    settle(&mut rt);
    rt
}

fn press(rt: &mut Runtime<State>, key: &str) {
    click(rt, key);
    settle(rt);
}

fn pick(rt: &mut Runtime<State>, mode: Mode) {
    press(rt, LIST_KEY);
    rt.resolve_popup(Some(id(mode))).expect("the item");
    settle(rt);
}

fn show(rt: &mut Runtime<State>, index: usize) {
    rt.update(move |s, tx| leave_listed(s, tx, index, Next::Show));
    settle(rt);
}

fn open(rt: &mut Runtime<State>, path: &Path) {
    rt.drop_files(vec![path.to_path_buf()], Some((400.0, 300.0)));
    settle(rt);
}

#[test]
fn a_mac_keeps_its_screenshot_key() {
    assert_eq!(chord(Mode::Edit, KeyPlatform::Mac), None);
    assert_eq!(chord(Mode::Source, KeyPlatform::Mac), Some("mod+shift+2"));
    for platform in [KeyPlatform::Windows, KeyPlatform::Linux] {
        assert_eq!(chord(Mode::Edit, platform), Some("mod+shift+3"));
    }
}

#[test]
fn the_buttons_name_the_modes_and_choose_them() {
    let mut rt = run(opened(&scratch_file("mode-buttons", b"# Title\n")));
    assert_eq!(rt.state.mode, Mode::Read, "a new file");
    assert!(has_text(&rt, "Read") && has_text(&rt, "Edit"));
    press(&mut rt, "mode-edit");
    assert_eq!(rt.state.mode, Mode::Edit);
    press(&mut rt, "mode-read");
    assert_eq!(rt.state.mode, Mode::Read);
}

#[test]
fn source_edit_is_in_the_list_of_the_edit_button() {
    let mut rt = run(opened(&scratch_file("mode-list", b"# Title\n")));
    press(&mut rt, LIST_KEY);
    let menu = rt.popup_menu().expect("the list");
    let items = menu.entries().iter().filter_map(|entry| match entry {
        PopupEntry::Item(item) => Some((item.id().to_owned(), item.is_checked(), item.enabled)),
        _ => None,
    });
    let expected = ["mode-edit", "mode-source"].map(|id| (id.to_owned(), false, true));
    assert_eq!(items.collect::<Vec<_>>(), expected);
    rt.resolve_popup(None).expect("closes");
    pick(&mut rt, Mode::Source);
    assert_eq!(rt.state.mode, Mode::Source);
    assert!(has_text(&rt, "Source Edit"), "the button says so");
    pick(&mut rt, Mode::Edit);
    assert_eq!(rt.state.mode, Mode::Edit);
    // From Read, the button goes to Edit, also after Source Edit.
    pick(&mut rt, Mode::Source);
    press(&mut rt, "mode-read");
    press(&mut rt, "mode-edit");
    assert_eq!(rt.state.mode, Mode::Edit);
}

#[test]
fn each_file_opens_in_the_mode_it_was_last_shown_in() {
    let config = config_folder("file-modes");
    let [first, second] = ["first", "second"].map(|name| scratch_file(name, b"text\n"));
    let mut rt = run(startup(Some(&first), Some(&config), None));
    press(&mut rt, "mode-edit");
    open(&mut rt, &second);
    assert_eq!(rt.state.mode, Mode::Read, "a new file");
    pick(&mut rt, Mode::Source);
    show(&mut rt, 0);
    assert_eq!(rt.state.mode, Mode::Edit);
    assert!(rt.state.page.is_some());
    show(&mut rt, 1);
    assert_eq!(rt.state.mode, Mode::Source);
    assert!(rt.state.page.is_none());

    // The last one shown comes back at the next start, and a closed file keeps its mode.
    let mut rt = run(startup(None, Some(&config), None));
    assert_eq!(rt.state.mode, Mode::Source);
    close_from_menu(&mut rt, "file-0");
    settle(&mut rt);
    open(&mut rt, &first);
    assert_eq!(rt.state.mode, Mode::Edit);
    press(&mut rt, "mode-read");
    let rt = run(startup(Some(&first), Some(&config), None));
    assert_eq!(rt.state.mode, Mode::Read);
    let _ = fs::remove_dir_all(&config);
}

#[test]
fn modes_that_cannot_be_read_are_left_as_they_are() {
    let config = config_folder("file-modes-damaged");
    let saved = config.join(FILE_MODES_FILE);
    fs::create_dir_all(&config).expect("folder");
    fs::write(&saved, b"\xff\xfe").expect("write");
    let file = scratch_file("damaged-modes", b"text\n");
    let mut rt = run(startup(Some(&file), Some(&config), None));
    assert!(file_modes::load(&saved, PATHS).is_err());
    assert!(rt.state.dialog.is_some(), "it is said");
    rt.update(|s, tx| {
        s.dialog = None;
        set_mode(s, tx, Mode::Edit);
    });
    settle(&mut rt);
    assert_eq!(fs::read(&saved).expect("read"), b"\xff\xfe");
    let _ = fs::remove_dir_all(&config);
}
