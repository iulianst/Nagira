use super::helpers::*;
use crate::view::panel::*;
use crate::*;
use rune::{PopupEntry, Runtime};

#[test]
fn only_the_rows_near_the_viewport_are_built() {
    let mut rt = Runtime::new(state_of(&long_document(2000)), view, (480.0, 240.0), env());
    rt.frame(0.0);
    settle(&mut rt);
    let built = built_paragraphs(&rt);
    assert!(
        built.len() < 100,
        "{} of 2000 rows built at the top",
        built.len()
    );
    assert!(built.iter().any(|t| t.starts_with("Paragraph 0 ")));

    rt.update(|_, tx| tx.scroll_to_y("doc", 1e6));
    rt.frame(0.0);
    let built = built_paragraphs(&rt);
    assert!(
        built.len() < 100,
        "{} of 2000 rows built at the end",
        built.len()
    );
    assert!(built.iter().any(|t| t.starts_with("Paragraph 1999 ")));
    assert!(!built.iter().any(|t| t.starts_with("Paragraph 0 ")));
}

#[test]
fn select_all_covers_rows_that_are_not_built() {
    let mut rt = Runtime::new(state_of(&long_document(2000)), view, (480.0, 240.0), env());
    rt.frame(0.0);
    settle(&mut rt);
    rt.update(|_, tx| tx.select_all_text("doc"));
    settle(&mut rt);
    let selected = rt.selected_text().expect("the document is selected");
    assert!(selected.contains("Paragraph 0 "));
    assert!(selected.contains("Paragraph 1999 "));
}

#[test]
fn a_right_press_on_a_file_offers_close() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    settle(&mut rt);
    let (x, y) = rt.find("file-0").expect("the file row");
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.0);
    rt.secondary_up(x, y);
    rt.frame(0.0);
    let menu = rt.popup_menu().expect("right press opens the item menu");
    let ids: Vec<&str> = menu
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            PopupEntry::Item(item) => Some(item.id()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, [CLOSE_FILE]);
}

#[test]
fn a_long_file_name_stays_on_one_line() {
    let long = scratch_copy(
        "a-file-name-much-too-long-for-the-panel-row-so-it-must-not-wrap-onto-a-second-line",
    );
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![long], Some((400.0, 300.0)));
    settle(&mut rt);
    let label = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("file-name-0"))
        .expect("the file name")
        .rect;
    assert!(
        label[3] < PANEL_ITEM_FONT.size * 2.0,
        "a name that wraps would be two lines tall: {label:?}"
    );
}

#[test]
fn a_dropped_file_joins_the_list_and_is_shown() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    settle(&mut rt);
    assert_eq!(panel_files(&rt), ["sample.md"]);
    assert!(has_text(&rt, "Nagira sample"), "the file is shown");
    assert_eq!(rt.state.active, Some(0));
}

#[test]
fn pressing_a_listed_file_shows_it() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    rt.drop_files(vec![second()], Some((400.0, 300.0)));
    settle(&mut rt);
    assert_eq!(panel_files(&rt), ["sample.md", "notes.md"]);
    assert_eq!(rt.state.active, Some(1), "the newest file is shown");

    click(&mut rt, "file-0");
    assert_eq!(rt.state.active, Some(0));
    assert!(has_text(&rt, "Nagira sample"));
    assert_eq!(
        rt.window_title(),
        Some(format!("Nagira — {}", fixture().display()).as_str())
    );
}

#[test]
fn closing_a_file_removes_it_and_leaves_the_shown_one_alone() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    rt.drop_files(vec![second()], Some((400.0, 300.0)));
    settle(&mut rt);
    click(&mut rt, "file-0");
    assert_eq!(rt.state.active, Some(0));

    // Closing the file after the shown one doesn't change what's shown.
    close_from_menu(&mut rt, "file-1");
    assert_eq!(panel_files(&rt), ["sample.md"]);
    assert_eq!(rt.state.active, Some(0));
    assert!(has_text(&rt, "Nagira sample"));
}

#[test]
fn closing_the_shown_file_shows_its_neighbour() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    rt.drop_files(vec![second()], Some((400.0, 300.0)));
    settle(&mut rt);
    close_from_menu(&mut rt, "file-1");
    assert_eq!(panel_files(&rt), ["sample.md"]);
    assert_eq!(rt.state.active, Some(0));
    assert!(has_text(&rt, "Nagira sample"), "the neighbour is shown");
}

#[test]
fn closing_the_last_file_empties_the_document_and_the_title() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    settle(&mut rt);
    close_from_menu(&mut rt, "file-0");
    assert_eq!(panel_files(&rt).len(), 0);
    assert_eq!(rt.state.active, None);
    assert_eq!(rt.state.items.len(), 0);
    assert_eq!(
        rt.window_title(),
        Some("Nagira"),
        "the title drops to the app name"
    );
}

#[test]
fn the_toggle_hides_and_shows_the_panel() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    assert!(rt.find("file-list").is_some(), "the panel starts open");
    click(&mut rt, "panel-toggle");
    assert!(rt.find("file-list").is_none(), "the panel hides");
    click(&mut rt, "panel-toggle");
    assert!(rt.find("file-list").is_some(), "the panel shows again");
}

#[test]
fn the_open_button_asks_the_os_and_lists_the_answer() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
    rt.frame(0.0);
    click(&mut rt, "open-button");
    assert!(
        rt.file_dialog().is_some(),
        "the open button asks for a file"
    );
    rt.resolve_file_dialog(None).unwrap();
    settle(&mut rt);
    assert!(
        panel_files(&rt).is_empty(),
        "a cancelled dialog changes nothing"
    );

    click(&mut rt, "open-button");
    rt.resolve_file_dialog(Some(fixture())).unwrap();
    settle(&mut rt);
    assert_eq!(panel_files(&rt), ["sample.md"]);
    assert!(has_text(&rt, "Nagira sample"));
}
