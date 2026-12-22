use super::helpers::*;
use crate::*;
use rune::MagnifyEvent;
use rune::Runtime;
use rune::WheelEvent;

#[test]
fn a_dropped_file_opens_it_and_names_the_window() {
    let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
    rt.frame(0.0);
    assert_eq!(rt.window_title(), None, "no title before anything opens");
    rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
    settle(&mut rt);
    assert!(
        has_text(&rt, "Nagira sample"),
        "the dropped file is rendered"
    );
    assert_eq!(
        rt.window_title(),
        Some(format!("Nagira — {}", fixture().display()).as_str()),
        "the title names the dropped file"
    );
}

#[test]
fn a_dropped_file_replaces_the_open_document() {
    let mut rt = Runtime::new(
        state_of("# Zebra title\n\nzebra body\n"),
        view,
        (480.0, 320.0),
        env(),
    );
    rt.frame(0.0);
    assert!(has_text(&rt, "Zebra title"));
    rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
    settle(&mut rt);
    assert!(
        has_text(&rt, "Nagira sample"),
        "the dropped file replaces the document"
    );
    assert!(!has_text(&rt, "Zebra title"), "the old document is gone");
}

#[test]
fn a_failed_drop_keeps_the_current_document_and_title() {
    let mut rt = Runtime::new(state_of("# Zebra title\n"), view, (480.0, 320.0), env());
    rt.frame(0.0);
    rt.drop_files(
        vec![PathBuf::from("does/not/exist.md")],
        Some((200.0, 100.0)),
    );
    settle(&mut rt);
    assert!(
        has_text(&rt, "Zebra title"),
        "a failed load keeps the document"
    );
    assert_eq!(rt.window_title(), None, "a failed load keeps the title");
}

#[test]
fn several_dropped_files_open_the_first_one() {
    let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
    rt.frame(0.0);
    rt.drop_files(
        vec![fixture(), PathBuf::from("does/not/exist.md")],
        Some((200.0, 100.0)),
    );
    settle(&mut rt);
    assert!(has_text(&rt, "Nagira sample"), "the first file opens");
    assert_eq!(
        rt.window_title(),
        Some(format!("Nagira — {}", fixture().display()).as_str())
    );
}

#[test]
fn an_empty_drop_changes_nothing() {
    let mut rt = Runtime::new(state_of("# Zebra title\n"), view, (480.0, 320.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![], Some((200.0, 100.0)));
    settle(&mut rt);
    assert!(has_text(&rt, "Zebra title"));
    assert_eq!(rt.window_title(), None);
}

#[test]
fn a_drop_keeps_the_text_zoom() {
    let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
    rt.frame(0.0);
    rt.magnify_event(
        MagnifyEvent::new(0.2)
            .at(200.0, 100.0)
            .wheel(true)
            .ticks(Some(1.0)),
    );
    settle(&mut rt);
    assert_eq!(rt.state.font_steps, 1);
    rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
    settle(&mut rt);
    assert_eq!(rt.state.font_steps, 1, "the zoom survives the drop");
    let size_of = |text: &str| {
        rt.elements()
            .iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
            .unwrap_or_else(|| panic!("missing text {text}"))
            .text_style
            .as_ref()
            .unwrap_or_else(|| panic!("missing style for {text}"))
            .size
    };
    assert!(
        (size_of("Nagira sample") - 28.0 * 1.05).abs() < 1e-3,
        "heading zooms with the text"
    );
    assert!(
        (size_of("A paragraph") - 13.0 * 1.05).abs() < 1e-3,
        "body zooms with the text"
    );
}

#[test]
fn a_drop_starts_the_new_document_at_the_top() {
    let long = format!(
        "# Head\n\n{}",
        (0..200)
            .map(|i| format!("line {i}\n\n"))
            .collect::<Vec<_>>()
            .concat()
    );
    let mut rt = Runtime::new(state_of(&long), view, (480.0, 240.0), env());
    rt.frame(0.0);
    settle(&mut rt);
    let (x, y) = rt.find("doc").expect("doc viewport");
    rt.pointer_move(x, y);
    for _ in 0..10 {
        rt.wheel_event(WheelEvent::new(0.0, -120.0).at(x, y).precise(true));
        settle(&mut rt);
    }
    assert!(rt.state.scroll_y > 0.0, "the old document is scrolled down");
    rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
    settle(&mut rt);
    assert!(
        rt.state.scroll_y <= 0.0,
        "the new document starts at its top"
    );
}
