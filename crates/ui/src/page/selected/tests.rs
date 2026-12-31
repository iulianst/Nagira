use nagira_markdown::PieceKind;
use rune::{Key, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::replaced::tests::open_selected;
use super::super::tests::{SAMPLE, click_box, field_rect, open, open_at, page, text};
use super::{Selected, Where};
use crate::State;
use crate::tests::helpers::{primary, settle};

fn select(rt: &mut Runtime<State>, anchor: u32, caret: u32) {
    rt.update(move |s: &mut State, _| {
        let text = s.doc.as_ref().expect("the document").text();
        let page = s.page.as_mut().expect("the page");
        page.select(text, Selected { anchor, caret });
    });
    settle(rt);
}

/// What is painted of each piece: the text, or `whole`.
fn painted(rt: &Runtime<State>) -> Vec<(usize, String)> {
    let page = page(rt);
    let pieces = page.split.pieces.iter().enumerate();
    let painted = pieces.filter_map(|(index, piece)| {
        if page.is_whole_selected(text(rt), index) {
            return Some((index, "whole".to_owned()));
        }
        if matches!(piece.kind, PieceKind::Table | PieceKind::Rule) {
            return None;
        }
        let content = &text(rt)[piece.content.start as usize..piece.content.end as usize];
        let range = page.selected_in(piece.content.start, content.len())?;
        Some((index, content[range].to_owned()))
    });
    painted.collect()
}

#[test]
fn each_block_shows_what_is_selected_of_it() {
    let source = "# Title\n\none\n\n- \n- two\n\n---\n\n| a |\n|---|\n\n```\ncode\n```\n\nend\n";
    let mut rt = open_at(source, 0);
    let place = |part: &str| source.find(part).expect("a part") as u32;
    select(&mut rt, place("tle"), place("nd\n"));
    let whole = "whole".to_owned();
    let expected = [
        "tle".to_owned(),
        "one".to_owned(),
        whole.clone(),
        "two".to_owned(),
        whole.clone(),
        whole,
        "code\n".to_owned(),
        "e".to_owned(),
    ];
    let shown: Vec<_> = painted(&rt).into_iter().map(|(_, text)| text).collect();
    let trimmed = |texts: &[String]| {
        texts
            .iter()
            .map(|t| t.trim().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(trimmed(&shown), trimmed(&expected));
}

#[test]
fn a_block_without_text_is_not_selected_in_part() {
    let source = "one\n\n| a |\n|---|\n| b |\n\ntwo\n";
    let mut rt = open_at(source, 0);
    let middle = source.find("|---").expect("the line") as u32;
    select(&mut rt, 1, middle);
    assert_eq!(painted(&rt), [(0, "ne".to_owned())]);
}

#[test]
fn a_selection_moves_nothing_on_the_page() {
    let mut rt = open_at(SAMPLE, 3);
    let places = |rt: &Runtime<State>| {
        let elements = rt.elements();
        // The toolbar names the block with the caret, so only the page counts.
        let top = field_rect(rt, 0)[1];
        let texts = elements
            .iter()
            .filter(|e| e.text.is_some() && e.rect[1] >= top);
        texts.map(|e| (e.text.clone(), e.rect)).collect::<Vec<_>>()
    };
    let before = places(&rt);
    select(&mut rt, 3, SAMPLE.len() as u32 - 2);
    assert!(page(&rt).selected.is_some());
    let mut after = places(&rt);
    // Rune lists what it highlights after the rest.
    let painted = after.split_off(before.len());
    assert_eq!(after, before);
    let painted: Vec<_> = painted.into_iter().filter_map(|(text, _)| text).collect();
    assert_eq!(painted.first().map(String::as_str), Some(" bold title"));
    assert!(painted.contains(&"[image: alone]".to_owned()));
    assert_eq!(painted.last().map(String::as_str), Some("Last"));
}

#[test]
fn a_task_box_keeps_the_selection() {
    let source = "one\n\n- [ ] task\n\nend\n";
    let mut rt = open_at(source, 0);
    let end = source.find("nd\n").expect("the end") as u32;
    select(&mut rt, 1, end);
    let place = page(&rt).active.place;
    click_box(&mut rt, 1);
    assert_eq!(page(&rt).active.place, place);
    assert_eq!(text(&rt), source.replace("[ ]", "[x]"));
    assert_eq!(
        page(&rt).selected,
        Some(Selected {
            anchor: 1,
            caret: end
        })
    );
    assert!(field_rect(&rt, 1)[2] > 0.0);
}

#[test]
fn copy_takes_what_is_selected_in_every_block() {
    let source = "# Title\n\n> one\n>\n> - two\n\n---\n\nend\n";
    let mut rt = open_at(source, 0);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let place = |part: &str| source.find(part).expect("a part") as u32;
    select(&mut rt, place("nd\n"), place("ne\n"));
    rt.key(primary('c'));
    settle(&mut rt);
    let copied = board.text().as_deref().cloned();
    assert_eq!(copied.as_deref(), Some("ne\n\n- two\n\n---\n\ne"));
    assert_eq!(text(&rt), source, "copying changes nothing");
    let selected = page(&rt).selected;
    assert_eq!(selected.map(|selected| selected.caret), Some(place("ne\n")));
}

#[test]
fn copy_of_what_has_no_text_keeps_the_clipboard() {
    let source = "one\n\ntwo\n";
    let mut rt = open_at(source, 0);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    select(&mut rt, 0, 2);
    rt.key(primary('c'));
    settle(&mut rt);
    select(&mut rt, 3, 5);
    rt.key(primary('c'));
    settle(&mut rt);
    let copied = board.text().as_deref().cloned();
    assert_eq!(copied.as_deref(), Some("on"));
}

#[test]
fn the_language_of_code_is_marked_when_delete_takes_it() {
    for (source, goes) in [
        ("```ru|st\ncode\n```\n\nne[xt\n", true),
        ("```|rust\ncode\n```\n\nne[xt\n", true),
        ("```rust|\ncode\n```\n\n---[\n", true),
        ("```ru|st\nco[de\n```\n\nnext\n", false),
        ("```ru|st\ncode[\n```\n", false),
        ("o[ne\n\n```ru|st\ncode\n```\n", false),
        ("o[ne\n\n```rust|\ncode\n```\n\nnext\n", false),
    ] {
        let (mut rt, _board) = open_selected(source);
        assert!(matches!(page(&rt).active.place, Where::Language(_)));
        let marked = page(&rt).selected_in_active(text(&rt));
        assert_eq!(marked, goes.then_some(0..4), "{source:?}");
        press(&mut rt, Key::Delete);
        assert_eq!(!text(&rt).contains("rust"), goes, "{source:?}");
    }
}

#[test]
fn the_language_of_a_formula_is_marked_when_all_of_it_is_selected() {
    for (source, key, is_whole) in [
        ("```mat|\nx\n```\n", Key::Right, true),
        ("one\n\n```mat|\nx\n```\n", Key::Down, true),
        ("> ```mat|\n> x\n> ```\n", Key::Down, true),
        ("```mat|\nx\n```\n", Key::Left, false),
    ] {
        let mut rt = open(source);
        // While it is typed, the caret stays in it.
        press(&mut rt, Key::Text("h".into()));
        press_with(&mut rt, key, shift());
        assert!(matches!(page(&rt).active.place, Where::Language(_)));
        let marked = page(&rt).selected_in_active(text(&rt));
        assert_eq!(marked, is_whole.then_some(0..4), "{source:?}");
        press(&mut rt, Key::Delete);
        assert_eq!(!text(&rt).contains("mat"), is_whole, "{source:?}");
    }
}
