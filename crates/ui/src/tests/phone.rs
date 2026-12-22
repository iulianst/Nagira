//! What a phone app uses: a document that is not a file, and the screen's safe area.

use super::helpers::*;
use crate::*;
use rune::{FileHandle, FileHandleProvider, Runtime};
use std::io::{self, Read, Write};

#[test]
fn a_bundled_document_is_shown_without_a_file_or_a_panel() {
    let mut rt = Runtime::new(
        State::preview("# Title\n\nbody\n", None),
        view,
        (360.0, 700.0),
        env(),
    );
    rt.frame(0.0);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Title"))
    );
    assert!(rt.find("panel").is_none(), "the file panel starts closed");
    assert_eq!(rt.state.shown_path(), None);
}

#[test]
fn the_view_keeps_clear_of_the_safe_area() {
    let mut rt = Runtime::new(state_of("body\n"), view, (360.0, 700.0), env());
    rt.frame(0.0);
    let (x, y) = rt.find("settings-button").expect("the toolbar is shown");

    rt.set_safe_area([40.0, 30.0, 20.0, 0.0]);
    // Rune eases the move to the new inset.
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    let (inset_x, inset_y) = rt.find("settings-button").expect("the toolbar is shown");
    assert!((inset_y - y - 40.0).abs() < 0.5, "{y} moved to {inset_y}");
    assert!((x - inset_x - 30.0).abs() < 0.5, "{x} moved to {inset_x}");
}

/// A picked document as the system hands it over: something to read, with no path.
struct Picked(Vec<u8>);

impl FileHandleProvider for Picked {
    fn reader(&self) -> io::Result<Box<dyn Read + Send>> {
        Ok(Box::new(io::Cursor::new(self.0.clone())))
    }

    fn writer(&self) -> io::Result<Box<dyn Write + Send>> {
        Err(io::Error::other("a picked document is never written"))
    }
}

fn phone() -> Runtime<State> {
    let bundled = State::preview("bundled\n", None);
    let mut rt = Runtime::new(bundled, view, (360.0, 700.0), env());
    rt.frame(0.0);
    rt
}

/// Presses the open button and answers the picker with `bytes`, or cancels it with `None`.
fn pick(rt: &mut Runtime<State>, bytes: Option<&[u8]>) {
    let (x, y) = rt.find("pick-button").expect("the open button");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    let handle = bytes.map(|bytes| FileHandle::from_provider("notes.md", Picked(bytes.to_vec())));
    rt.resolve_file_dialog_handle(handle)
        .expect("a picker is open");
    // The replaced text fades out.
    rt.frame(0.0);
    rt.frame(1.0);
}

fn shows(rt: &Runtime<State>, text: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(text))
}

#[test]
fn a_picked_document_is_shown_under_its_name() {
    let mut rt = phone();
    pick(&mut rt, Some(b"# Picked\n"));
    assert!(shows(&rt, "Picked"));
    assert!(shows(&rt, "notes.md"));
    assert!(!shows(&rt, "bundled"));
}

#[test]
fn cancelling_the_picker_keeps_the_document() {
    let mut rt = phone();
    pick(&mut rt, None);
    assert!(shows(&rt, "bundled"));
}

#[test]
fn a_picked_file_that_is_not_utf8_is_reported_and_keeps_the_document() {
    let mut rt = phone();
    pick(&mut rt, Some(&[0xFF, 0xFE, 0x00]));
    assert!(matches!(rt.state.dialog, Some(crate::Dialog::Error(_))));
    assert!(shows(&rt, "bundled"));
}

#[test]
fn a_picked_file_over_the_limit_is_reported_and_keeps_the_document() {
    let mut rt = phone();
    pick(&mut rt, Some(&vec![b'a'; crate::picker::LIMIT + 1]));
    assert!(matches!(rt.state.dialog, Some(crate::Dialog::Error(_))));
    assert!(shows(&rt, "bundled"));
}

#[test]
fn a_phone_has_no_file_panel_and_a_desktop_no_open_button_in_the_top_toolbar() {
    let rt = phone();
    assert!(rt.find("panel-toggle").is_none());
    let mut desktop = Runtime::new(state_of("a\n"), view, (900.0, 700.0), env());
    desktop.frame(0.0);
    assert!(desktop.find("pick-button").is_none());
    assert!(desktop.find("panel-toggle").is_some());
}
