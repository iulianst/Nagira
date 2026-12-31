use nagira_core::history::StepKind;
use nagira_markdown::PieceKind;
use rune::clipboard::MemoryClipboard;
use rune::{ClipboardOffer, Ime, Key, PointerPress, PopupEntry, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::mouse::tests::selected;
use super::super::tests::{assert_focused, click_at, field_rect, open, page, shown, text};
use super::super::{Selected, Where};
use crate::document::undo::Way;
use crate::tests::helpers::{centre, primary, settle};
use crate::{State, commands};

/// More than any line is wide, in points.
const FAR: f32 = 500.0;

/// The page of `text`, with the caret at `|`, and a clipboard that holds `held`.
fn open_with(text: &str, held: &str) -> (Runtime<State>, MemoryClipboard) {
    let mut rt = open(text);
    let board = rune::clipboard::memory();
    board.set_text(held);
    rt.use_clipboard(&board);
    (rt, board)
}

/// As [`open_with`], with a selection that was started at `[`.
fn open_selected(text: &str, held: &str) -> (Runtime<State>, MemoryClipboard) {
    let (mut rt, board) = open_with(&text.replacen('[', "", 1), held);
    let (anchor, caret) = (text.find('['), text.find('|'));
    let (anchor, caret) = anchor.zip(caret).expect("a selection");
    let anchor = (anchor - usize::from(caret < anchor)) as u32;
    rt.update(move |s: &mut State, _| {
        let text = s.doc.as_ref().expect("the document").text();
        let page = s.page.as_mut().expect("the page");
        let caret = page.caret();
        page.select(text, Selected { anchor, caret });
    });
    settle(&mut rt);
    (rt, board)
}

/// A place in the text of a field: this many points from its start, on its first line.
fn at(rt: &Runtime<State>, piece: usize, x: f32) -> (f32, f32) {
    let [left, top, ..] = field_rect(rt, piece);
    (left + x, top + 10.0)
}

/// Where a piece is drawn. A rule has no key, so it is between its neighbours.
fn piece_rect(rt: &Runtime<State>, piece: usize) -> [f32; 4] {
    if page(rt).split.pieces[piece].kind != PieceKind::Rule {
        return field_rect(rt, piece);
    }
    let [x, top, width, height] = field_rect(rt, piece - 1);
    let below = field_rect(rt, piece + 1)[1];
    [x, top + height, width, below - top - height]
}

fn right_click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.016);
    rt.secondary_up(x, y);
    settle(rt);
}

/// The ids of the items that can be picked, without the commands that format.
fn usable(rt: &Runtime<State>) -> Vec<&str> {
    let menu = rt.popup_menu().expect("the menu");
    let items = menu.entries().iter().filter_map(|entry| match entry {
        PopupEntry::Item(item) => item.is_enabled().then(|| item.id()),
        _ => None,
    });
    let is_own = |id: &&str| commands::Command::from_id(id).is_none();
    items.filter(is_own).collect()
}

fn pick(rt: &mut Runtime<State>, id: &str) {
    rt.resolve_popup(Some(id)).expect("an item to pick");
    settle(rt);
}

fn press_menu_key(rt: &mut Runtime<State>) {
    press(rt, Key::ContextMenu);
}

/// Closes the menu, and checks that no other one waits behind it.
fn close(rt: &mut Runtime<State>) {
    rt.resolve_popup(None).expect("the menu");
    settle(rt);
    assert!(rt.popup_menu().is_none(), "one menu only");
}

#[test]
fn the_menu_has_its_items_in_the_language_of_the_app() {
    let (mut rt, _board) = open_with("one|\n", "");
    let spanish = nagira_i18n::Localizer::for_locale(Some("es-ES"));
    rt.update(move |s: &mut State, _| s.localizer = spanish.into());
    let point = at(&rt, 0, 5.0);
    right_click(&mut rt, point);
    let menu = rt.popup_menu().expect("the menu");
    let names = menu.entries().iter().map(|entry| match entry {
        PopupEntry::Item(item) => item.title(),
        PopupEntry::Submenu { title, .. } => title,
        _ => "-",
    });
    let expected = [
        "Cortar",
        "Copiar",
        "Pegar",
        "Seleccionar todo",
        "-",
        "Deshacer",
        "Rehacer",
        "-",
        "Formato",
        "Tipo de bloque: Párrafo",
        "Enlace",
        "Insertar tabla",
    ];
    assert_eq!(names.collect::<Vec<_>>(), expected);
    close(&mut rt);
}

#[test]
fn a_right_click_over_the_selection_keeps_it() {
    for (source, piece) in [
        ("one\n\n[two|\n\nthree\n", 1),
        ("one\n\n|two[\n\nthree\n", 1),
        ("[one\n\ntwo\n\nthree|\n", 1),
        ("|one\n\n| a |\n|---|\n\nthree[\n", 1),
        ("[one\n\n---\n\nthree|\n", 1),
    ] {
        let (mut rt, _board) = open_selected(source, "");
        let before = selected(&rt);
        let [x, y, _, height] = piece_rect(&rt, piece);
        let point = (x + 10.0, y + height / 2.0);
        right_click(&mut rt, point);
        assert!(usable(&rt).contains(&"copy"), "{source:?}");
        assert_eq!(selected(&rt), before);
        close(&mut rt);
        assert_eq!(selected(&rt), before);
        assert_focused(&rt, source);
    }
}

#[test]
fn a_right_click_beside_the_selection_moves_the_caret() {
    for source in ["[one|\n\ntwo\n\nthree\n", "[one\n\ntwo|\n\nthree\n"] {
        let (mut rt, _board) = open_selected(source, "");
        let point = at(&rt, 2, FAR);
        right_click(&mut rt, point);
        assert_eq!(usable(&rt), ["paste", "select-all"]);
        assert_eq!(shown(&rt), "one\n\ntwo\n\nthree|\n");
        assert!(page(&rt).ends().range().is_empty());
        close(&mut rt);
        assert_focused(&rt, "after the menu");
    }
}

#[test]
fn a_table_a_rule_an_image_and_code_have_the_menu() {
    let source = "|one\n\n| a |\n|---|\n\n---\n\n![b](u)\n\n```\ncode\n```\n";
    for piece in 1..5 {
        let (mut rt, _board) = open_with(source, "");
        let [x, y, _, height] = piece_rect(&rt, piece);
        let (x, y) = (x + 10.0, y + height / 2.0);
        let mut clicked = open(source);
        click_at(&mut clicked, x, y);
        let place = page(&clicked).active.place;
        assert_eq!(place.piece(), Some(piece));
        right_click(&mut rt, (x, y));
        assert_eq!(usable(&rt), ["paste", "select-all"], "{piece}");
        assert_eq!(page(&rt).active.place, place);
        close(&mut rt);
        assert_focused(&rt, "after the menu");
        assert_eq!(text(&rt), source.replacen('|', "", 1));
    }
}

#[test]
fn the_empty_row_and_the_space_around_the_text_have_the_menu() {
    let (mut rt, _board) = open_with("one|\n\n---\n", "x");
    right_click(&mut rt, (400.0, 1300.0));
    assert_eq!(page(&rt).active.place, Where::End);
    close(&mut rt);
    let rows = rt.elements();
    let key = page(&rt).active_key();
    let row = rows.iter().find(|e| e.key.as_deref() == Some(&key));
    let [x, y, ..] = row.expect("the row with the caret").rect;
    right_click(&mut rt, (x + 5.0, y + 5.0));
    assert_eq!(page(&rt).active.place, Where::End);
    pick(&mut rt, "paste");
    let pasted = text(&rt).to_owned();
    assert_eq!(pasted.trim_end(), "one\n\n---\n\nx");
    // Left of the page.
    let (_, y) = at(&rt, 0, 0.0);
    let left = field_rect(&rt, 0)[0] - 15.0;
    right_click(&mut rt, (left, y));
    assert_eq!(shown(&rt), format!("|{pasted}"));
    close(&mut rt);
}

#[test]
fn a_right_click_on_a_task_box_does_not_check_it() {
    let (mut rt, _board) = open_with("one|\n\n- [ ] task\n", "");
    let key = format!("box-{}", page(&rt).ids[1]);
    let boxed = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(&key));
    right_click(&mut rt, centre(boxed.expect("the box").rect));
    close(&mut rt);
    assert_eq!(shown(&rt), "one\n\n- [ ] |task\n");
}

#[test]
fn cut_is_the_same_as_the_key() {
    for (source, after) in [
        ("one [two| three\n", "one | three\n"),
        ("a **[bold|** b\n", "a | b\n"),
        ("```\nco[d|e\n```\n", "```\nco|e\n```\n"),
        ("> |quote[\n", "> |\n"),
    ] {
        let (mut by_key, _board) = open_selected(source, "");
        by_key.key(primary('x'));
        settle(&mut by_key);
        let (mut rt, board) = open_selected(source, "");
        let before = selected(&rt);
        press_menu_key(&mut rt);
        assert_eq!(usable(&rt), ["cut", "copy", "paste", "select-all"]);
        pick(&mut rt, "cut");
        assert_eq!(shown(&rt), shown(&by_key));
        assert_eq!(shown(&rt), after);
        assert_focused(&rt, source);
        assert!(!board.text().expect("what was cut").is_empty());
        // One step takes it back, with what was selected.
        press_menu_key(&mut rt);
        pick(&mut rt, "undo");
        assert_eq!(selected(&rt), before);
        press_menu_key(&mut rt);
        assert_eq!(usable(&rt), ["cut", "copy", "paste", "select-all", "redo"]);
        pick(&mut rt, "redo");
        assert_eq!(shown(&rt), after);
    }
}

#[test]
fn several_blocks_are_copied_and_cut() {
    let (mut rt, board) = open_selected("o[ne\n\n- two|\n", "");
    let point = at(&rt, 1, 5.0);
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["cut", "copy", "paste", "select-all"]);
    pick(&mut rt, "copy");
    let by_menu = board.text().expect("a copy").to_string();
    rt.key(primary('c'));
    settle(&mut rt);
    assert_eq!(by_menu, "ne\n\n- two");
    assert_eq!(board.text().expect("a copy").to_string(), by_menu);
    assert_eq!(selected(&rt), "o[ne\n\n- two|\n");
    board.set_text("");
    right_click(&mut rt, point);
    pick(&mut rt, "cut");
    assert_eq!(board.text().expect("what was cut").to_string(), by_menu);
    assert_eq!(shown(&rt), "o|\n");
    assert_focused(&rt, "after the cut");
    press_menu_key(&mut rt);
    pick(&mut rt, "undo");
    assert_eq!(selected(&rt), "o[ne\n\n- two|\n");
}

#[test]
fn paste_goes_where_the_click_was_and_is_one_step() {
    let (mut rt, _board) = open_with("one|\r\n\r\ntwo\r\n", "a\nb");
    let point = at(&rt, 1, FAR);
    right_click(&mut rt, point);
    pick(&mut rt, "paste");
    let pasted = shown(&rt);
    let (mut by_key, _board) = open_with("one\r\n\r\ntwo|\r\n", "a\nb");
    by_key.key(primary('v'));
    settle(&mut by_key);
    assert_eq!(pasted, shown(&by_key));
    assert!(text(&rt).starts_with("one\r\n\r\ntwoa\r\n"), "{pasted:?}");
    assert_focused(&rt, "after Paste");
    press_menu_key(&mut rt);
    pick(&mut rt, "undo");
    assert_eq!(shown(&rt), "one\r\n\r\ntwo|\r\n");
}

#[test]
fn paste_replaces_the_selection_of_a_block() {
    let (mut rt, _board) = open_selected("one [two| three\n", "2");
    press_menu_key(&mut rt);
    pick(&mut rt, "paste");
    assert_eq!(shown(&rt), "one 2| three\n");
}

#[test]
fn paste_is_greyed_without_text() {
    let (mut rt, board) = open_with("one|\n", "");
    board.set_offer(ClipboardOffer::new().mime("image/png", vec![1]));
    let point = at(&rt, 0, 5.0);
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["select-all"]);
    close(&mut rt);
    let empty = rune::clipboard::memory();
    rt.use_clipboard(&empty);
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["select-all"]);
    close(&mut rt);
    board.set_offer(ClipboardOffer::new().mime("UTF8_STRING", b"x".to_vec()));
    rt.use_clipboard(&board);
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["paste", "select-all"]);
}

#[test]
fn select_all_does_not_scroll() {
    let source = format!("|{}", "some words\n\n".repeat(300));
    let (mut rt, _board) = open_with(&source, "x");
    let point = at(&rt, 3, 5.0);
    right_click(&mut rt, point);
    pick(&mut rt, "select-all");
    let all = text(&rt).trim_end().to_owned();
    assert_eq!(selected(&rt), format!("[{all}|\n\n"));
    assert!(rt.state.scroll_y < 1.0, "{}", rt.state.scroll_y);
}

#[test]
fn paste_works_with_the_caret_out_of_view() {
    let source = format!("one\n\ntwo|\n\n{}", "some words\n\n".repeat(300));
    let (mut rt, _board) = open_with(&source, "x");
    rt.key(primary('a'));
    settle(&mut rt);
    rt.wheel(400.0, 700.0, -3000.0);
    settle(&mut rt);
    let key = page(&rt).active_key();
    let is_built =
        |rt: &Runtime<State>| rt.elements().iter().any(|e| e.key.as_deref() == Some(&key));
    assert!(!is_built(&rt), "the caret is scrolled away");
    let length = text(&rt).len();
    right_click(&mut rt, (400.0, 700.0));
    assert_eq!(usable(&rt), ["cut", "copy", "paste", "select-all"]);
    pick(&mut rt, "paste");
    assert_ne!(text(&rt).len(), length);
    assert_focused(&rt, "the caret is in view again");
}

#[test]
fn the_history_is_the_one_of_the_document() {
    let (mut rt, _board) = open_with("one|\n\ntwo\n", "x");
    press(&mut rt, Key::Text("1".into()));
    let point = at(&rt, 1, FAR);
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["paste", "select-all", "undo"]);
    pick(&mut rt, "undo");
    assert_eq!(shown(&rt), "one|\n\ntwo\n");
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["paste", "select-all", "redo"]);
    pick(&mut rt, "redo");
    assert_eq!(shown(&rt), "one1|\n\ntwo\n");
}

#[test]
fn text_being_composed_is_written_once() {
    let compose = |rt: &mut Runtime<State>| {
        rt.ime(Ime::Preedit("日本".into(), Some((6, 6)), Vec::new()));
        settle(rt);
        assert!(rt.state.is_composing());
    };
    // In the block with that text, and in another one.
    for (piece, after) in [(0, "a日本|\n\nb\n"), (1, "a日本\n\nb|\n")] {
        let (mut rt, _board) = open_with("a|\n\nb\n", "x");
        compose(&mut rt);
        let point = at(&rt, piece, FAR);
        right_click(&mut rt, point);
        assert_eq!(usable(&rt), ["paste", "select-all", "undo"]);
        assert_eq!(shown(&rt), after);
        pick(&mut rt, "paste");
        assert_eq!(shown(&rt), after.replace('|', "x|"));
        assert_focused(&rt, "after Paste");
        for before in [after, "a|\n\nb\n"] {
            press_menu_key(&mut rt);
            pick(&mut rt, "undo");
            assert_eq!(shown(&rt), before);
        }
    }
    // The menu does not wait for the composition to end by itself.
    let (mut rt, _board) = open_with("a|\n", "x");
    compose(&mut rt);
    rt.update(|s: &mut State, tx| super::open(s, PointerPress { x: 5.0, y: 5.0 }, tx));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a日本|\n");
    pick(&mut rt, "undo");
    assert_eq!(shown(&rt), "a|\n");
}

#[test]
fn what_the_keys_selected_is_kept() {
    let (mut rt, _board) = open_with("one|\n\ntwo\n", "x");
    press_with(&mut rt, Key::Down, shift());
    let before = selected(&rt);
    assert!(page(&rt).selected.is_some());
    let point = at(&rt, 1, 1.0);
    right_click(&mut rt, point);
    assert_eq!(selected(&rt), before);
}

#[test]
fn shift_f10_opens_the_menu_and_keeps_the_selection() {
    for source in ["one [two| three\n", "o[ne\n\ntw|o\n", "o|ne\n\ntw[o\n"] {
        let (mut rt, _board) = open_selected(source, "");
        press_with(&mut rt, Key::Function(10), shift());
        assert_eq!(usable(&rt), ["cut", "copy", "paste", "select-all"]);
        close(&mut rt);
        assert_eq!(selected(&rt), source);
        assert_focused(&rt, source);
    }
}

#[test]
fn a_right_click_on_a_bullet_opens_the_menu_of_its_item() {
    let (mut rt, _board) = open_with("one|\n\n- two\n- three\n", "");
    let point = at(&rt, 2, -10.0);
    right_click(&mut rt, point);
    assert_eq!(usable(&rt), ["paste", "select-all"]);
    close(&mut rt);
    assert_eq!(shown(&rt), "one\n\n- two\n- |three\n");
    assert_focused(&rt, "after the menu");
    // Over the selection it keeps that.
    let (mut rt, _board) = open_selected("o[ne\n\n- two\n- three|\n", "");
    let point = at(&rt, 1, -10.0);
    right_click(&mut rt, point);
    assert!(usable(&rt).contains(&"cut"));
    assert_eq!(selected(&rt), "o[ne\n\n- two\n- three|\n");
}

#[test]
fn the_menu_has_the_commands() {
    let (mut rt, _board) = open_selected("one [two| three\n", "");
    press_menu_key(&mut rt);
    pick(&mut rt, "bold");
    assert_eq!(text(&rt), "one **two** three\n");
    press_menu_key(&mut rt);
    let menu = rt.popup_menu().expect("the menu");
    assert!(menu.find("bold").is_some_and(rune::PopupItem::is_checked));
    pick(&mut rt, "heading-2");
    assert_eq!(text(&rt), "## one **two** three\n");
    assert_focused(&rt, "after the menu");
}

#[test]
fn the_menu_names_a_link_and_the_language_where_they_are() {
    let find = |source: &str, id: &str| {
        let (mut rt, _board) = open_with(source, "");
        press_menu_key(&mut rt);
        let menu = rt.popup_menu().expect("the menu");
        menu.find(id)
            .map(|item| (item.title().to_owned(), item.is_enabled()))
    };
    let is = |name: &str, is_enabled| Some((name.to_owned(), is_enabled));
    assert_eq!(find("[on|e](u)\n", "link"), is("Edit link", true));
    assert_eq!(find("on|e\n", "link"), is("Link", true));
    assert_eq!(find("on|e\n", "code-language"), None);
    let code = "```rust\non|e\n```\n";
    assert_eq!(
        find(code, "code-language"),
        is("Language of the code", true)
    );
    assert_eq!(find(code, "link"), is("Link", false));
}

#[test]
fn the_menu_of_a_diagram() {
    let source = "a|\n\n```mermaid\ngraph TD\nA\n```\n\nb\n";
    let (mut rt, _) = open_with(source, "");
    let before = text(&rt).to_owned();
    let place = centre(field_rect(&rt, 0));
    right_click(&mut rt, place);
    for id in ["show-in-source", "delete-diagram"] {
        assert!(!usable(&rt).contains(&id), "{id} in text");
    }
    close(&mut rt);
    let place = centre(field_rect(&rt, 1));
    right_click(&mut rt, place);
    for id in ["cut", "copy", "show-in-source", "delete-diagram"] {
        assert!(usable(&rt).contains(&id), "{id}");
    }
    pick(&mut rt, "delete-diagram");
    assert_eq!(shown(&rt), "a\n\n|\n\nb\n");
    assert_focused(&rt, "after the menu");
    let doc = rt.state.doc.as_ref().expect("the document");
    assert_eq!(doc.steps(Way::Undo), [StepKind::DeleteDiagram]);
    rt.key(primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), before);
    // The keys of the frame reach the menu too.
    press_menu_key(&mut rt);
    assert!(usable(&rt).contains(&"show-in-source"));
}
