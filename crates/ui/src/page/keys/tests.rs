use rune::{Key, KeyEvent, KeyPlatform, Mods, Runtime};

use super::shows;
use crate::State;
use crate::page::code::tests::{on, with_clipboard};
use crate::page::tests::{
    SAMPLE, assert_focused, click_at, field_rect, open, open_at, page, shown, text,
};
use crate::page::{CellPlace, Where};
use crate::tests::helpers::settle;

pub(in crate::page) fn press_with(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

pub(in crate::page) fn press(rt: &mut Runtime<State>, key: Key) {
    press_with(rt, key, Mods::default());
}

pub(in crate::page) fn shift() -> Mods {
    Mods {
        shift: true,
        ..Mods::default()
    }
}

/// Presses keys, and checks the document, the caret and the focus after each.
fn goes(before: &str, steps: &[(Key, &str)]) {
    let mut rt = open(before);
    for (key, after) in steps {
        press(&mut rt, key.clone());
        assert_eq!(shown(&rt), *after, "{key:?} from {before:?}");
        assert_focused(&rt, after);
    }
}

/// Where the caret is drawn.
pub(in crate::page) fn caret_rect(rt: &Runtime<State>) -> [f32; 4] {
    rt.input_caret(&page(rt).active_key()).expect("a caret")
}

/// Presses a key until the caret stays, and returns the places it was at.
fn walk(rt: &mut Runtime<State>, key: &Key) -> Vec<(Where, u32)> {
    let place = |rt: &Runtime<State>| (page(rt).active.place, page(rt).caret());
    let mut places = vec![place(rt)];
    loop {
        rt.key(KeyEvent {
            key: key.clone(),
            mods: Mods::default(),
        });
        rt.frame(0.0);
        if places.last() == Some(&place(rt)) {
            return places;
        }
        places.push(place(rt));
        assert!(places.len() < 100_000, "the caret goes round");
    }
}

/// Goes through a document with Right, and checks that each step passes something that shows.
fn check_walk(source: &str) {
    let mut rt = open_at(source, 0);
    press_with(
        &mut rt,
        Key::Home,
        Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        },
    );
    let places = walk(&mut rt, &Key::Right);
    assert_eq!(text(&rt), source, "moving changes nothing");
    let page = page(&rt);
    let fielded = |piece: &usize| page.has_field(source, *piece) && !page.is_table(*piece);
    for piece in (0..page.split.pieces.len()).filter(fielded) {
        let start = page.split.pieces[piece].content.start;
        let (_, field) = page.field_at(source, Where::Piece(piece), start);
        let inside = places
            .iter()
            .filter(|(place, _)| *place == Where::Piece(piece))
            .map(|(_, caret)| caret - start);
        let mut stops: Vec<u32> = inside.collect();
        // A fence with no line of code after it has a place on its own line only.
        let on_fence = places
            .iter()
            .any(|(place, _)| *place == Where::Language(piece));
        if stops.is_empty() && page.split.pieces[piece].content.is_empty() && on_fence {
            continue;
        }
        assert!(!stops.is_empty(), "piece {piece} is passed over");
        let shows = |from: u32, to: u32| shows(&field, &(from as usize..to as usize));
        // In text of both directions the caret follows what is seen.
        let is_mixed = field.text.chars().any(|c| {
            super::is_right_to_left(&c.to_string())
                || matches!(c, '\u{200f}' | '\u{202a}'..='\u{202e}')
        });
        for pair in stops.windows(2).filter(|_| !is_mixed) {
            assert!(pair[0] < pair[1], "piece {piece} goes back: {pair:?}");
            assert!(shows(pair[0], pair[1]), "{piece}: {pair:?}");
        }
        let end = field.text.len() as u32;
        assert!(!shows(0, stops[0]));
        assert!(!shows(stops.pop().unwrap_or(end), end));
    }
    let back = walk(&mut rt, &Key::Left);
    // The row below a table or an image that a document starts with is not on the way back.
    let in_fields = |places: &[(Where, u32)]| {
        let is_field = |place: &&(Where, u32)| place.0.field_piece().is_some();
        places.iter().filter(is_field).count()
    };
    assert_eq!(in_fields(&back), in_fields(&places), "as many steps back");
    assert_eq!(text(&rt), source);
}

#[test]
fn right_goes_through_the_whole_document() {
    check_walk(&SAMPLE.replace('\n', "\r\n"));
    check_walk(SAMPLE);
    for source in [
        "a 👍🏽 é **b👨‍👩‍👧** c",
        "**a**\n\n*b* `c`\n\n[d](e)\n",
        "> ```\n> a\n>\n> b\n> ```\n\n- \n- c\n",
        "a\n\n\n\n\nb\n\n\n",
        "",
    ] {
        check_walk(source);
    }
}

#[test]
fn right_goes_through_every_file() {
    for (name, source) in crate::documents::files() {
        // Each step draws a frame. The longest files are of the same blocks.
        if source.len() < 3_000 {
            println!("{name}");
            check_walk(&source);
        }
    }
}

#[test]
fn a_fence_without_a_line_of_code_can_be_reached() {
    for key in [Key::Left, Key::Up] {
        goes("- ```\n|open", &[(key, "- ```|\nopen")]);
    }
    goes("> > ```|\n> code", &[(Key::Right, "> > ```\n> |code")]);
    let mut rt = open("> > ```|\n> code");
    press(&mut rt, Key::Down);
    assert_eq!(page(&rt).active.place, Where::Piece(1));
    let mut rt = open("- ```\nopen|");
    let [x, y, _, height] = field_rect(&rt, 0);
    click_at(&mut rt, x + 5.0, y + height / 2.0);
    assert_eq!(shown(&rt), "- ```|\nopen");
}

#[test]
fn down_goes_from_the_line_of_a_fence_to_its_code() {
    for source in ["```rust|\nabc\n```", "```rust|\n\n```"] {
        let mut rt = open(source);
        press(&mut rt, Key::Down);
        assert_eq!(page(&rt).active.place, Where::Piece(0), "{source:?}");
        assert_focused(&rt, source);
    }
}

#[test]
fn arrows_at_the_edge_of_right_to_left_text_follow_it() {
    goes("א|\n\nb", &[(Key::Left, "א\n\n|b"), (Key::Left, "א|\n\nb")]);
}

#[test]
fn down_keeps_the_column() {
    let source = "A paragraph with some words\n\n# A heading of many words\n\nx\n\n| t |\n|---|\n\n---\n\n![i](u)\n\n\
        ```\nshort\na longer line of code here\n```\n\nThe last paragraph has words\n";
    let mut rt = open_at(source, 0);
    let rect = field_rect(&rt, 0);
    click_at(&mut rt, rect[0] + 150.0, rect[1] + 9.0);
    let first = caret_rect(&rt)[0];
    let mut seen = Vec::new();
    for _ in 0..6 {
        press(&mut rt, Key::Down);
        assert_focused(&rt, "after Down");
        seen.push((page(&rt).active.place, caret_rect(&rt)[0]));
    }
    let places: Vec<_> = seen.iter().map(|(place, _)| *place).collect();
    let cell = Where::Cell(CellPlace {
        piece: 3,
        row: 0,
        column: 0,
    });
    let [heading, short, code, last] = [1, 2, 6, 7].map(Where::Piece);
    assert_eq!(places, [heading, short, cell, code, code, last]);
    for (place, x) in [seen[0], seen[4], seen[5]] {
        assert!((x - first).abs() < 10.0, "{place:?} at {x}, not {first}");
    }
    for expected in [code, code, cell, short, heading, Where::Piece(0)] {
        press(&mut rt, Key::Up);
        assert_eq!(page(&rt).active.place, expected);
    }
    assert!((caret_rect(&rt)[0] - first).abs() < 5.0);
    assert_eq!(text(&rt), source);
}

#[test]
fn down_goes_through_each_line_of_a_wrapped_paragraph() {
    let long = "word **bold** and more ".repeat(20);
    let mut rt = open(&format!("|x\n\n{long}\n\ny"));
    let rect = field_rect(&rt, 0);
    let mut last = rect[1];
    click_at(&mut rt, rect[0] + 590.0, rect[1] + 9.0);
    let lines = (field_rect(&rt, 1)[3] / caret_rect(&rt)[3]).round() as usize;
    for line in 0..=lines {
        press(&mut rt, Key::Down);
        let y = caret_rect(&rt)[1];
        assert!(y > last, "line {line} at {y} after {last}");
        last = y;
    }
    assert_eq!(
        page(&rt).active.place,
        Where::Piece(2),
        "after {lines} lines"
    );
}

#[test]
fn down_at_the_end_goes_to_the_row_after() {
    for block in [
        "| b |\n|---|",
        "---",
        "![b](u)",
        "```\nb\n```",
        "<div>\nb\n",
    ] {
        let source = format!("a\n\n{block}");
        for key in [Key::Down, Key::Right] {
            let mut rt = open_at(&source, 0);
            for _ in 0..12 {
                press(&mut rt, key.clone());
            }
            assert_eq!(page(&rt).active.place, Where::End, "{key:?} {block:?}");
            assert_focused(&rt, block);
            assert_eq!(text(&rt), source);
            press(&mut rt, Key::Up);
            assert!(page(&rt).active.place.field_piece().is_some(), "{block:?}");
            assert_focused(&rt, block);
        }
    }
}

#[test]
fn arrows_do_nothing_at_the_ends() {
    for source in ["a\n\nb\n\n", "> a", "```\na", "> - a\n>\n"] {
        let mut rt = open_at(source, 0);
        for key in [
            Key::Up,
            Key::Left,
            Key::Down,
            Key::Right,
            Key::Right,
            Key::Down,
        ] {
            for _ in 0..3 {
                press(&mut rt, key.clone());
                assert_eq!(text(&rt), source, "{key:?}");
                assert_focused(&rt, source);
            }
        }
        let last = page(&rt).split.pieces.last().expect("a piece").content.end;
        assert_eq!(page(&rt).caret(), last);
    }
}

#[test]
fn the_caret_scrolls_into_view() {
    let source = "A paragraph of words.\n\n".repeat(200);
    let mut rt = open_at(&source, 0);
    let is_seen = |rt: &Runtime<State>| {
        let [_, y, _, height] = caret_rect(rt);
        (0.0..=1400.0 - height).contains(&y)
    };
    for step in 0..80 {
        press(&mut rt, Key::Down);
        assert!(is_seen(&rt), "after {step} lines");
    }
    let caret = page(&rt).caret();
    rt.update(|_, tx| tx.scroll_to_y("doc", 0.0));
    settle(&mut rt);
    press(&mut rt, Key::Text("x".to_owned()));
    assert_eq!(page(&rt).caret(), caret + 1);
    assert!(is_seen(&rt), "after typing");
}

#[test]
fn down_works_after_scrolling_away() {
    let source = "A paragraph of words.\n\n".repeat(400);
    for (key, piece) in [(Key::Down, 201), (Key::Up, 199), (Key::Right, 201)] {
        let start = 200 * 23 + 21;
        let mut rt = open_at(&source, start);
        rt.update(|s, tx| {
            let id = s.page.as_ref().expect("the page").active.id;
            tx.scroll_into_view(s.page_row_key(id));
        });
        settle(&mut rt);
        assert!(rt.state.scroll_y > 1000.0);
        rt.update(|_, tx| tx.scroll_to_y("doc", 0.0));
        settle(&mut rt);
        press(&mut rt, key.clone());
        assert_eq!(page(&rt).active.place, Where::Piece(piece), "{key:?}");
        assert_focused(&rt, "after the key");
        let y = caret_rect(&rt)[1];
        assert!((0.0..1400.0).contains(&y), "{key:?}: {y}");
    }
}

#[test]
fn a_zoom_does_not_scroll_to_the_caret() {
    let source = "A paragraph of words.\n\n".repeat(200);
    let mut rt = open_at(&source, 0);
    rt.update(|_, tx| tx.scroll_to_y("doc", 2000.0));
    settle(&mut rt);
    rt.update(|s, tx| crate::zoom::zoom(s, tx, 1.0));
    settle(&mut rt);
    assert!(rt.state.scroll_y > 1500.0, "at {}", rt.state.scroll_y);
}

#[test]
fn tab_never_moves_the_focus() {
    for source in [
        "|a",
        "# a|",
        "> a|",
        "```\na|\n```",
        "- a|",
        "a\n\n|\n\nb",
        "```a|\nb\n```",
    ] {
        for mods in [Mods::default(), shift()] {
            let mut rt = open(source);
            press_with(&mut rt, Key::Tab, mods);
            assert_focused(&rt, source);
            assert!(!text(&rt).contains('\t'));
        }
    }
}

#[test]
fn control_with_tab_or_enter_does_nothing() {
    for key in [Key::Tab, Key::Enter] {
        let mut rt = open("- a\n- b|");
        let mods = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        };
        press_with(&mut rt, key, mods);
        assert_eq!(shown(&rt), "- a\n- b|");
        assert_focused(&rt, "after the key");
    }
}

#[test]
fn enter_reaches_its_rule() {
    goes("- a|b", &[(Key::Enter, "- a\n- |b")]);
    goes("a\n\n|\n\nb", &[(Key::Enter, "a\n\n|\n\nb")]);
    goes("```rust|\na\n```", &[(Key::Enter, "```rust\n|a\n```")]);
}

#[test]
fn enter_over_a_selection_deletes_it_first() {
    let mut rt = open("|abcd");
    rt.update(|s, _| {
        let page = s.page.as_mut().expect("the page");
        page.active.edit.set_selection(1, 3);
    });
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "a\n\n|d");
}

/// Selects bytes of the text in the field with the caret.
fn select(rt: &mut Runtime<State>, from: usize, to: usize) {
    rt.update(move |s, _| {
        let page = s.page.as_mut().expect("the page");
        page.active.edit.set_selection(from, to);
    });
    settle(rt);
}

#[test]
fn enter_over_all_of_a_block_leaves_it_empty() {
    for (source, start, end, after) in [
        ("- a\n- bcd\n- e", 6, 9, "- a\n- |\n- e"),
        ("1. bcd", 3, 6, "1. |"),
        ("> a\n>\n> bcd", 8, 11, "> a\n>\n> |"),
        ("- bcd\n  - e", 2, 5, "- |\n  - e"),
    ] {
        let mut rt = open_at(source, start);
        select(&mut rt, 0, (end - start) as usize);
        press(&mut rt, Key::Enter);
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(shown(&rt), after.replace('|', "x|"), "{source:?}");
    }
}

#[test]
fn shift_enter_over_a_selection_deletes_only_where_it_breaks() {
    for (source, selected, after) in [
        ("# abcd", (1, 3), "# abc|d"),
        ("![x](u)ab", (7, 9), "![x](u)ab|"),
        ("---a", (3, 4), "---a|"),
        ("a `bcd` e", (4, 5), "a `bc|d` e"),
        ("abcd", (0, 2), "ab|cd"),
        ("abcd", (1, 3), "a\\\n|d"),
        ("```\nabcd\n```", (1, 3), "```\na\n|d\n```"),
    ] {
        let start = if source.starts_with('`') { 4 } else { 0 };
        let mut rt = open_at(source, start);
        select(&mut rt, selected.0, selected.1);
        press_with(&mut rt, Key::Enter, shift());
        assert_eq!(shown(&rt), after, "{source:?}");
    }
    let mut rt = open("```rust|\na\n```");
    select(&mut rt, 0, 4);
    press_with(&mut rt, Key::Enter, shift());
    // In the tag of code, it goes to the code.
    assert_eq!(shown(&rt), "```rust\n|a\n```");
}

#[test]
fn enter_below_html_at_the_end_starts_a_paragraph() {
    let source = "<div>\nraw\n</div>";
    let mut rt = open_at(source, 0);
    click_at(&mut rt, 500.0, 1200.0);
    assert_eq!(page(&rt).active.place, Where::End);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), format!("{source}\n\nx|"));
}

#[test]
fn shift_enter_reaches_its_rule() {
    let mut rt = open("a|b");
    press_with(&mut rt, Key::Enter, shift());
    assert_eq!(shown(&rt), "a\\\n|b");
    assert_focused(&rt, "after Shift+Enter");
}

#[test]
fn backspace_reaches_its_rule() {
    goes(
        "- a\n- |b",
        &[(Key::Backspace, "- a\n\n|b"), (Key::Backspace, "- a|b")],
    );
    goes("a\n\n**|b**", &[(Key::Backspace, "a|**b**")]);
    goes("a\n\n|\n\nb", &[(Key::Backspace, "a|\n\nb")]);
    goes(
        "```\na\n```\n\n|b",
        &[(Key::Backspace, "```\na|\n```\n\nb")],
    );
    goes("---|", &[(Key::Backspace, "|"), (Key::Backspace, "|")]);
}

#[test]
fn backspace_takes_back_what_was_just_typed() {
    let mut rt = open("|");
    for _ in 0..3 {
        press(&mut rt, Key::Text("-".to_owned()));
    }
    assert_eq!(page(&rt).active.place, Where::After(0));
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "--|");
    let mut rt = open("```|");
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "``|");
    assert_focused(&rt, "after the fence");
    let mut rt = open("```\n``|");
    press(&mut rt, Key::Text("`".to_owned()));
    assert_eq!(page(&rt).active.place, Where::After(0));
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "```\n``|");
}

#[test]
fn backspace_below_a_block_deletes_a_rule_only() {
    for (source, after) in [
        ("a\n\n---", "a\n\n|"),
        ("a\n\n![b](u)", "a\n\n|"),
        ("a\n\n```\nb\n```\n", "a\n\n```\nb|\n```\n"),
        ("a\n\n| b |\n|---|\n", "a\n\n| b| |\n|---|\n"),
    ] {
        let mut rt = open_at(source, 0);
        click_at(&mut rt, 500.0, 1200.0);
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), after, "in {source:?}");
        assert_focused(&rt, source);
    }
}

#[test]
fn delete_reaches_its_rule() {
    goes("a|\n\n- b", &[(Key::Delete, "a|b")]);
    goes("**a|**\n\nb", &[(Key::Delete, "**a|**b")]);
    goes("a\n\n|\n\nb", &[(Key::Delete, "a\n\n|b")]);
}

#[test]
fn tab_reaches_its_rule() {
    let mut rt = open("- a\n- b|");
    press(&mut rt, Key::Tab);
    assert_eq!(shown(&rt), "- a\n  - b|");
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(shown(&rt), "- a\n- b|");
    assert_focused(&rt, "after Shift+Tab");
}

#[test]
fn an_empty_row_goes_when_the_caret_leaves() {
    let mut rt = open("a|\n\nb");
    press(&mut rt, Key::Enter);
    let after = text(&rt).to_owned();
    assert_eq!(page(&rt).row_index(&after), Some(1));
    press(&mut rt, Key::Down);
    assert_eq!(page(&rt).active.place, Where::Piece(1));
    assert_eq!(page(&rt).row_index(&after), None);
    assert_eq!(text(&rt), after);
}

#[test]
fn an_input_method_keeps_the_keys() {
    for key in [Key::Enter, Key::Tab, Key::Down, Key::Right] {
        let mut rt = open("- a|\n\nb");
        rt.ime(rune::Ime::Preedit("に".into(), Some((3, 3)), Vec::new()));
        settle(&mut rt);
        press(&mut rt, key.clone());
        // Rune itself ends the composition at some keys, and the text is then written.
        assert_eq!(text(&rt).replace('に', ""), "- a\n\nb", "{key:?}");
        assert_eq!(page(&rt).active.place, Where::Piece(0));
    }
}

#[test]
fn control_with_home_and_end_goes_to_the_ends() {
    let mut rt = open("# a\n\nb|c\n\nd\n");
    let mods = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    };
    press_with(&mut rt, Key::End, mods);
    assert_eq!(shown(&rt), "# a\n\nbc\n\nd|\n");
    press_with(&mut rt, Key::Home, mods);
    assert_eq!(shown(&rt), "# |a\n\nbc\n\nd\n");
}

#[test]
fn control_with_end_and_home_goes_to_blocks_out_of_view() {
    for end in ["b", "---"] {
        let source = "A paragraph of words.\n\n".repeat(400) + end;
        let mut rt = open_at(&source, 0);
        let mods = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        };
        for (key, caret) in [(Key::End, source.len() as u32), (Key::Home, 0)] {
            press_with(&mut rt, key.clone(), mods);
            assert_eq!(page(&rt).caret(), caret, "{key:?}");
            assert_focused(&rt, end);
            let y = caret_rect(&rt)[1];
            assert!((0.0..1400.0).contains(&y), "{key:?}: {y}");
        }
    }
}

#[test]
fn enter_works_after_scrolling_away() {
    let source = "- item\n".repeat(400);
    let mut rt = open_at(&source, 6);
    rt.update(|_, tx| tx.scroll_to_y("doc", 5000.0));
    settle(&mut rt);
    press(&mut rt, Key::Enter);
    assert!(text(&rt).starts_with("- item\n- \n- item\n"));
    assert_focused(&rt, "after Enter");
    let y = caret_rect(&rt)[1];
    assert!((0.0..1400.0).contains(&y), "at {y}");
}

#[test]
fn edit_mode_opens_at_the_caret() {
    let source = "A paragraph of words.\n\n".repeat(400);
    let mut rt = open_at(&source, 0);
    rt.update(|s, tx| {
        crate::set_mode(s, tx, crate::mode::Mode::Source);
        let doc = s.doc.as_mut().expect("the document");
        doc.edit.set_caret(300 * 23);
        crate::set_mode(s, tx, crate::mode::Mode::Edit);
    });
    settle(&mut rt);
    assert_eq!(page(&rt).caret(), 300 * 23);
    assert_focused(&rt, "after the change of mode");
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

    #[test]
    fn right_goes_through_a_nested_document(source in crate::documents::nested()) {
        check_walk(&source);
    }
}

#[test]
fn right_goes_through_a_table_in_a_quote_with_tabs() {
    check_walk(">\t| a | b |\n>\t|---|---|\n| c | d |\n>\t\n>\ta ");
}

#[test]
fn code_without_a_line_does_not_take_the_next_quote() {
    for (before, after) in [
        ("> ```|\n\n> b", "> ```\n> x|\n\n> b"),
        ("> ```ru|st\n\n> b", "> ```rust\n> x|\n\n> b"),
        ("- > ```|\n\n  > b", "- > ```\n  > x|\n\n  > b"),
        ("- ```|\n\n  b", "- ```\n  x|\n  b"),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Enter);
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(shown(&rt), after, "{before:?}");
    }
    for key in [Key::Down, Key::Right] {
        let mut rt = open("> ```|\n\n> b");
        press(&mut rt, key);
        assert_eq!(page(&rt).active.place, Where::Piece(1), "in the paragraph");
    }
}

#[test]
fn text_typed_above_a_table_stays_out_of_it() {
    // The text right above is one block with the table's lines, which are a table without it.
    for (before, after) in [
        ("- a|\n  | t |\n  |---|\n", "- cd|\n  | t |\n  |---|\n"),
        ("a|\n| t |\n|---|\n", "cd|\n| t |\n|---|\n"),
        ("- a|\n\n  | t |\n  |---|\n", "- cd|\n\n  | t |\n  |---|\n"),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Backspace);
        assert!(
            matches!(page(&rt).active.place, Where::After(_)),
            "{before:?}"
        );
        for letter in ["c", "d"] {
            press(&mut rt, Key::Text(letter.into()));
        }
        assert_eq!(shown(&rt), after);
        let mut rt = open(before);
        press(&mut rt, Key::Backspace);
        press(&mut rt, Key::Down);
        assert!(
            matches!(page(&rt).active.place, Where::Cell(_)),
            "{before:?}"
        );
        press(&mut rt, Key::Text("x".into()));
        assert!(text(&rt).contains("| xt |\n"), "{:?}", text(&rt));
    }
    for (before, after) in [
        ("- a|\n  | t |\n  |---|\n", "- c|\n  | t |\n  |---|\n"),
        (
            "1. a|\r\n   | t |\r\n   |---|",
            "1. c|\r\n   | t |\r\n   |---|",
        ),
        (
            "- > a|\n  > | t |\n  > |---|",
            "- > c|\n  > | t |\n  > |---|",
        ),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Backspace);
        for letter in [" ", " ", "c"] {
            press(&mut rt, Key::Text(letter.into()));
        }
        assert_eq!(shown(&rt), after);
    }
    for before in ["- a|\n  | t |\n  |---|\n", "a|\n| t |\n|---|\n"] {
        let mut rt = open(before);
        press(&mut rt, Key::Backspace);
        let emptied = shown(&rt);
        for key in [Key::Enter, Key::Backspace, Key::Delete, Key::Tab] {
            press(&mut rt, key);
            assert_eq!(shown(&rt), emptied);
        }
    }
}

#[test]
fn backspace_in_an_emptied_item_deletes_no_syntax() {
    for (before, after) in [
        ("- a|\n  ```\n  b\n  ```", "x|\n\n```\nb\n```"),
        ("- a|\n  ***", "x|\n\n***"),
    ] {
        let mut rt = open(before);
        for _ in 0..4 {
            press(&mut rt, Key::Backspace);
        }
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(shown(&rt), after, "{before:?}");
    }
}

/// Presses `keys` and types an `x`.
fn check_keys(before: &str, keys: &[Key], after: &str) {
    let mut rt = open(before);
    for key in keys {
        press(&mut rt, key.clone());
    }
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), after, "{before:?} and {keys:?}");
}

#[test]
fn an_item_above_a_block_of_the_same_item_takes_the_keys() {
    let enter = [Key::Enter];
    check_keys(
        "- a|\n  ```\n  b\n  ```",
        &enter,
        "- a\n- x|\n  ```\n  b\n  ```",
    );
    check_keys("- a|\n  # b", &enter, "- a\n- x|\n  # b");
    check_keys("- a|\n  <div>", &enter, "- a\n- x|\n  <div>");
    let nested = [Key::Enter, Key::Tab];
    check_keys("- a|\n  # b", &nested, "- a\n  - x|\n    # b");
    check_keys(
        "- a|\n  ```\n  b\n  ```",
        &nested,
        "- a\n  - x|\n    ```\n    b\n    ```",
    );
    for last in [Key::Enter, Key::Backspace] {
        let keys = [Key::Enter, last];
        check_keys("- a|\n  # b", &keys, "- a\n\nx|\n\n# b");
        check_keys("- a|\n  ```\n  b\n  ```", &keys, "- a\n\nx|\n\n```\nb\n```");
    }
    let twice = [Key::Backspace, Key::Backspace];
    check_keys("- a|\n  # b", &twice, "x|\n\n# b");
    check_keys("- > a|\n  >\n  > b", &twice, "- > x|\n  >\n  > b");
}

#[test]
fn a_new_line_of_indented_code_or_html_stays_in_it() {
    check_keys("    a|", &[Key::Enter], "    a\n    x|");
    let code = [Key::Enter, Key::Text("x".into()), Key::Enter];
    check_keys("    a|", &code, "    a\n    x\n    x|");
    let spaces = [Key::Enter, Key::Text(" ".into()), Key::Text(" ".into())];
    check_keys("    a|", &spaces, "    a\n      x|");
    check_keys("<div>\na|\n</div>", &[Key::Enter], "<div>\na\nx|\n</div>");
    let mut rt = open_at("<b>\na  \n", 0);
    click_at(&mut rt, 500.0, 1200.0);
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), "<b>\na  \n\nx|");
    check_keys("<div>|", &[Key::Enter], "<div>\nx|");
}

#[test]
fn spaces_on_a_bare_line_of_quoted_code_are_all_kept() {
    let space = || Key::Text(" ".into());
    let before = "> ```\n> a\n>|\n> b\n> ```";
    check_keys(
        before,
        &[space(), space()],
        "> ```\n> a\n>   x|\n> b\n> ```",
    );
    check_keys(before, &[Key::Tab], "> ```\n> a\n>     x|\n> b\n> ```");
}

/// Shift+Tab is written `←`, Tab `→`, Enter `\n` and Backspace `⌫`. Anything else is typed.
pub(in crate::page) fn press_all(rt: &mut Runtime<State>, keys: &str) {
    for key in keys.chars() {
        match key {
            '←' => press_with(rt, Key::Tab, shift()),
            '→' => press(rt, Key::Tab),
            '\n' => press(rt, Key::Enter),
            '⌫' => press(rt, Key::Backspace),
            _ => press(rt, Key::Text(key.to_string())),
        }
    }
}

#[test]
fn a_list_gets_no_blank_lines_from_items_that_were_empty() {
    let list = "- a|\n- b\n  - c";
    for (before, keys, after) in [
        (list, "\nx\n→y", "- a\n- x\n  - y|\n- b\n  - c"),
        (list, "\n→←x\n→y", "- a\n- x\n  - y|\n- b\n  - c"),
        (list, "\n→x\ny\n\nz", "- a\n  - x\n  - y\n- z|\n- b\n  - c"),
        (list, "\n→\nx", "- a\n- x|\n- b\n  - c"),
        ("> - a|\n> - b", "\n→x", "> - a\n>   - x|\n> - b"),
        ("- a\n  - x|", "⌫y", "- a\n  - y|"),
        ("- a\n  - x|", "⌫←y", "- a\n- y|"),
        ("a\n- x|", "⌫y", "a\n- y|"),
        // A list with blank lines between its items goes on with them.
        ("- a\n\n- b|", "\n→x", "- a\n\n- b\n\n  - x|"),
        // Without its text, the item keeps the blank line that it needs.
        ("- a|", "\n→", "- a\n\n  - |"),
        ("- a|", "\n→⌫x", "- a\n\n  x|"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, keys);
        assert_eq!(shown(&rt), after, "{before:?} and {keys:?}");
    }
}

fn go_to(rt: &mut Runtime<State>, caret: u32) {
    rt.update(|s, _| {
        s.on_page(|page, doc| page.set_caret(doc.text(), caret));
    });
    settle(rt);
}

/// Goes to the block above and back, which ends at the same place.
fn move_away_and_back(rt: &mut Runtime<State>) {
    let caret = page(rt).caret();
    press(rt, Key::Up);
    assert_ne!(page(rt).caret(), caret, "it went away");
    go_to(rt, caret);
}

#[test]
fn an_empty_item_that_the_caret_left_gets_no_blank_line_when_it_gets_text() {
    let mut rt = open("1. a|\n2. b");
    press_all(&mut rt, "\n→");
    assert_eq!(shown(&rt), "1. a\n\n   1. |\n2. b");
    move_away_and_back(&mut rt);
    press_all(&mut rt, "x\n→");
    move_away_and_back(&mut rt);
    press_all(&mut rt, "←y");
    assert_eq!(shown(&rt), "1. a\n   1. x\n   2. y|\n2. b");

    // Also when text above or below it changed in between.
    for other in [0, 14] {
        let mut rt = open("a\n\n- b|\n- c\n\nd");
        press_all(&mut rt, "\n→");
        let caret = page(&rt).caret();
        let other = if other == 0 {
            0
        } else {
            text(&rt).len() as u32
        };
        go_to(&mut rt, other);
        press_all(&mut rt, "x");
        let caret = caret + u32::from(other == 0);
        go_to(&mut rt, caret);
        press_all(&mut rt, "y");
        assert!(text(&rt).contains("- b\n  - y\n- c"), "{:?}", text(&rt));
    }
}

#[test]
fn text_that_enter_split_joins_again_with_its_space() {
    for (before, keys, after) in [
        ("## a |b", "\n⌫", "## a |b"),
        ("## a| b", "\n⌫", "## a| b"),
        ("a |b", "\n⌫", "a |b"),
        ("a|b", "\n⌫", "a|b"),
        ("a  |b", "\n⌫", "a  |b"),
        ("> a |b", "\n⌫", "> a |b"),
        ("- a |b", "\n⌫⌫", "- a |b"),
        ("**a |b**", "\n⌫", "**a |b**"),
        ("a |b", "\nx⌫⌫", "a |b"),
        ("a |**b**", "\n⌫", "a |**b**"),
        ("**a** |b", "\n⌫", "**a** |b"),
        ("## a |b ##", "\n⌫", "## a |b ##"),
        ("a\n|b", "\n⌫", "a |b"),
        ("``a`b``\n|`c`", "\n⌫", "``a`b`` |`c`"),
        ("`` a`b ``\n|`c`", "\n⌫", "`` a`b `` |`c`"),
        // With the space, the line of the star would be an item.
        ("a\n*\n|b", "\n⌫", "a\n*|b"),
        ("> a\n>*\n> |b", "\n⌫", "> a\n>*|b"),
        // Caps Lock gives capitals without Shift.
        ("a |b", "\nWX⌫⌫⌫", "a |b"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, keys);
        assert_eq!(shown(&rt), after, "{before:?} and {keys:?}");
    }
    let mut rt = open("## a |b");
    press(&mut rt, Key::Enter);
    move_away_and_back(&mut rt);
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "## a |b");
    let mut rt = open("a |b");
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Delete);
    assert_eq!(text(&rt), "a b");
}

#[test]
fn a_blank_line_that_the_item_needs_stays() {
    // The numbers other than 1 do not start a list right below a paragraph.
    let mut rt = open("1. a\n   1. x|");
    press_all(&mut rt, "\n");
    assert_eq!(shown(&rt), "1. a\n   1. x\n   2. |");
    move_away_and_back(&mut rt);
    press_all(&mut rt, "y");
    assert_eq!(shown(&rt), "1. a\n   1. x\n   2. y|");
    // One that was in the document before is not an edit's to delete.
    let mut rt = open("- a\n\n  - |");
    press_all(&mut rt, "x");
    move_away_and_back(&mut rt);
    press_all(&mut rt, "y");
    assert_eq!(shown(&rt), "- a\n\n  - xy|");
}

#[test]
fn what_a_deletion_makes_of_a_block_is_there_at_once() {
    for (source, key) in [
        ("x|```\none\n\n# two\n\n- three\n", Key::Backspace),
        ("|x# one\n\ntwo\n", Key::Delete),
        ("one\nx|===\n\ntwo\n", Key::Backspace),
    ] {
        let mut rt = open(source);
        // The title bar has a button that comes with the first edit.
        press(&mut rt, Key::Text("y".to_owned()));
        press(&mut rt, Key::Backspace);
        let places = |rt: &Runtime<State>| {
            let elements = rt.elements().into_iter();
            elements.map(|e| e.rect).collect::<Vec<_>>()
        };
        let before = places(&rt);
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 120.0);
        let first = places(&rt);
        settle(&mut rt);
        assert_ne!(before, first, "{source:?}");
        assert_eq!(first, places(&rt), "{source:?}");
    }
}

/// As in each field of Rune. On a Mac, the key only deletes.
#[test]
fn shift_delete_cuts() {
    for (before, right, after, cut) in [
        ("one t|wo\n\nthree\n", 5, "one t|ree\n", "wo\n\nth"),
        ("one t|wo\n", 2, "one t|\n", "wo"),
        // Nothing is selected.
        ("one t|wo\n\nthree\n", 0, "one t|wo\n\nthree\n", "old"),
        ("one|\n\nthree\n", 0, "one|\n\nthree\n", "old"),
        ("a|**b**\n", 0, "a|**b**\n", "old"),
    ] {
        let mut rt = open(before);
        rt.set_key_platform(KeyPlatform::Windows);
        let board = with_clipboard(&mut rt);
        for _ in 0..right {
            press_with(&mut rt, Key::Right, shift());
        }
        press_with(&mut rt, Key::Delete, shift());
        assert_eq!((&*shown(&rt), &*on(&board)), (after, cut), "{before:?}");
    }
    let mut rt = open("one t|wo\n\nthree\n");
    rt.set_key_platform(KeyPlatform::Mac);
    let board = with_clipboard(&mut rt);
    for _ in 0..5 {
        press_with(&mut rt, Key::Right, shift());
    }
    press_with(&mut rt, Key::Delete, shift());
    assert_eq!((&*shown(&rt), &*on(&board)), ("one t|ree\n", "old"));
}
