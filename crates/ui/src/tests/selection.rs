use super::helpers::*;
use crate::links::menu::COPY;
use crate::style::*;
use crate::view::panel::*;
use crate::view::*;
use crate::*;
use rune::PopupEntry;

#[test]
fn the_selection_is_a_translucent_gray_of_the_text_color() {
    for dark in [false, true] {
        let t = theme(dark);
        let fill = selection_fill(&t);
        assert_eq!(fill.a, SELECTION_ALPHA);
        assert_eq!((fill.r, fill.g, fill.b), (t.text.r, t.text.g, t.text.b));
    }
}

#[test]
fn the_panel_is_darker_than_the_window_in_both_appearances() {
    for dark in [false, true] {
        assert_ne!(panel_fill(dark), theme(dark).bg);
        assert_ne!(panel_fill(dark), theme(dark).card);
    }
}

#[test]
fn ctrl_a_then_ctrl_c_copies_the_whole_document() {
    let (mut rt, board) = copying_runtime(TWO_PARAGRAPHS);
    rt.key(primary('a'));
    rt.frame(0.1);
    rt.key(primary('c'));
    rt.frame(0.2);
    let copied = board.content().expect("ctrl+c copied something");
    assert_eq!(copied.text(), "Title\nFirst paragraph.\nSecond paragraph.");
}

#[test]
fn dragging_across_paragraphs_selects_and_copies_the_text_between() {
    let (mut rt, board) = copying_runtime(TWO_PARAGRAPHS);
    let first = text_rect(&rt, "First paragraph.");
    let second = text_rect(&rt, "Second paragraph.");
    drag(
        &mut rt,
        (first[0] + 1.0, centre(first).1),
        (second[0] + second[2] + 5.0, centre(second).1),
    );
    assert_eq!(
        rt.selected_text().as_deref(),
        Some("First paragraph.\nSecond paragraph.")
    );
    rt.key(primary('c'));
    rt.frame(0.1);
    let copied = board.content().expect("ctrl+c copied the selection");
    assert_eq!(copied.text(), "First paragraph.\nSecond paragraph.");
}

#[test]
fn right_click_offers_copy_and_select_all() {
    let (mut rt, _board) = copying_runtime(TWO_PARAGRAPHS);
    let (x, y) = centre(text_rect(&rt, "Second paragraph."));
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.0);
    rt.secondary_up(x, y);
    rt.frame(0.0);
    let menu = rt.popup_menu().expect("right-click opens the menu");
    let ids: Vec<&str> = menu
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            PopupEntry::Item(item) => Some(item.id()),
            _ => None,
        })
        .collect();
    assert!(ids.contains(&COPY), "menu items: {ids:?}");
    assert!(ids.contains(&SELECT_ALL), "menu items: {ids:?}");
}

#[test]
fn select_all_from_the_menu_selects_the_document() {
    let (mut rt, _board) = copying_runtime(TWO_PARAGRAPHS);
    let (x, y) = centre(text_rect(&rt, "Second paragraph."));
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.0);
    rt.secondary_up(x, y);
    rt.frame(0.0);
    rt.resolve_popup(Some(SELECT_ALL))
        .expect("select all is in the menu");
    rt.frame(0.1);
    assert_eq!(
        rt.selected_text().as_deref(),
        Some("Title\nFirst paragraph.\nSecond paragraph.")
    );
}

#[test]
fn copy_from_the_menu_copies_the_selection() {
    let (mut rt, board) = copying_runtime(TWO_PARAGRAPHS);
    rt.key(primary('a'));
    rt.frame(0.1);
    // On the text itself: beside it, macOS selects the nearest word before opening the menu.
    let line = text_rect(&rt, "Second paragraph.");
    let (x, y) = (line[0] + 5.0, centre(line).1);
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.0);
    rt.secondary_up(x, y);
    rt.frame(0.0);
    rt.resolve_popup(Some(COPY)).expect("copy is in the menu");
    rt.frame(0.1);
    let copied = board.content().expect("the menu's copy copied something");
    assert_eq!(copied.text(), "Title\nFirst paragraph.\nSecond paragraph.");
}

#[test]
fn table_cells_and_code_blocks_copy_with_the_text() {
    let markdown = "| Name | Value |\n| --- | --- |\n| a | 1 |\n\n```\nfn main() {}\n```\n";
    let (mut rt, board) = copying_runtime(markdown);
    rt.key(primary('a'));
    rt.frame(0.1);
    rt.key(primary('c'));
    rt.frame(0.2);
    let copied = board.content().expect("ctrl+c copied the document");
    assert!(copied.text().contains("Name\tValue"), "{:?}", copied.text());
    assert!(copied.text().contains("a\t1"), "{:?}", copied.text());
    assert!(
        copied.text().contains("fn main() {}"),
        "{:?}",
        copied.text()
    );
}
