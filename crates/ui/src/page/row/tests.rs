use rune::Key;

use super::super::keys::tests::{press, press_all};
use super::super::tests::{assert_focused, open, open_at, page, shown, text};
use super::Where;

#[test]
fn enter_beside_a_block_writes_nothing_until_text_is_typed() {
    for (before, keys, after) in [
        // At the start of a block the row is above it.
        ("a\n\n## |b", "\nx", "a\n\nx|\n\n## b"),
        ("a\n\n## |b", "\n\n\n\nx", "a\n\nx|\n\n## b"),
        ("## |b", "\nx", "x|\n\n## b"),
        ("a\n\n|b", "\nx", "a\n\nx|\n\nb"),
        ("a\n# |b", "\nx", "a\n\nx|\n\n# b"),
        ("> |b", "\nx", "> x|\n>\n> b"),
        ("|b\n===", "\nx", "x|\n\nb\n==="),
        ("a\r\n\r\n|b", "\nx", "a\r\n\r\nx|\r\n\r\nb"),
        // At the end it is below.
        ("a|\n\nb", "\nx", "a\n\nx|\n\nb"),
        ("a|", "\n\nx", "a\n\nx|"),
        ("# a|\nb", "\nx", "# a\n\nx|\n\nb"),
        ("---|\n", "\nx", "---\n\nx|\n"),
        // In a quote the next Enter goes out of it.
        ("> a|", "\nx", "> a\n>\n> x|"),
        ("> a|", "\n\nx", "> a\n\nx|"),
        ("> > a|", "\n\n\nx", "> > a\n\nx|"),
        ("> |b", "\n\nx", "x|\n\n> b"),
        ("a\n\n> |b", "\n\nx", "a\n\nx|\n\n> b"),
        ("a\r\n> |b", "\n\nx", "a\r\n\r\nx|\r\n\r\n> b"),
        ("> > |b", "\n\nx", "> x|\n>\n> > b"),
        ("> > |b", "\n\n\nx", "x|\n\n> > b"),
        // The rest of a quote keeps its empty first line.
        ("> a\n>\n> |b", "\n\nx", "> a\n\nx|\n>\n> b"),
        ("> a|\n>\n> b", "\n\nx", "> a\n\nx|\n>\n> b"),
        // Text goes on with a marker, as on any row.
        ("a|", "\n- x\ny", "a\n\n- x\n- y|"),
    ] {
        let mut rt = open(before);
        let source = text(&rt).to_owned();
        let rows = keys.trim_end_matches(|c| c != '\n');
        let rows = if keys.contains("- ") { "\n" } else { rows };
        press_all(&mut rt, rows);
        assert!(
            matches!(page(&rt).active.place, Where::New(_) | Where::Below(_)),
            "{before:?}"
        );
        assert_eq!(text(&rt), source, "{before:?}");
        assert_focused(&rt, before);
        press_all(&mut rt, &keys[rows.len()..]);
        assert_eq!(shown(&rt), after, "{before:?} and {keys:?}");
        assert_focused(&rt, before);
    }
}

#[test]
fn leaving_an_empty_row_changes_nothing() {
    for before in ["a\n\n## |b\n\nc", "a\n\nb|\n\nc", "a\n\n> b|\n\nc"] {
        for key in [
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Backspace,
            Key::Delete,
        ] {
            let mut rt = open(before);
            press(&mut rt, Key::Enter);
            press(&mut rt, key.clone());
            assert!(
                page(&rt).active.place.field_piece().is_some(),
                "{before:?} {key:?}"
            );
            assert_eq!(text(&rt), before.replace('|', ""), "{before:?} {key:?}");
            assert_focused(&rt, before);
            let doc = rt.state.doc.as_ref().expect("the document");
            assert!(!doc.is_dirty(), "{before:?} {key:?}");
        }
        let mut rt = open(before);
        press_all(&mut rt, "\n⌫");
        assert_eq!(shown(&rt), before, "Backspace goes back");
    }
}

#[test]
fn a_space_on_an_empty_row_writes_nothing() {
    let mut rt = open("a|\n\nb");
    press_all(&mut rt, "\n ");
    assert_eq!(text(&rt), "a\n\nb");
    press_all(&mut rt, "x");
    assert_eq!(shown(&rt), "a\n\nx|\n\nb");
}

#[test]
fn an_empty_row_is_drawn_where_its_text_will_be() {
    for (before, row) in [
        ("a\n\n> |b\n\nc", 1),
        ("a\n\n> b|\n\nc", 2),
        ("a\n\n|b\n\nc", 1),
        ("a\n\nb|\n\nc", 2),
        ("|a\n\nb", 0),
        ("a\n\n> > |b", 1),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Enter);
        assert_eq!(page(&rt).row_index(text(&rt)), Some(row), "{before:?}");
        press_all(&mut rt, "x");
        let place = page(&rt).active.place;
        assert_eq!(place, Where::Piece(row), "{before:?}");
    }
}

#[test]
fn the_caret_in_a_blank_line_of_a_quote_is_after_its_signs() {
    for (source, at, after) in [
        ("> a\n>\n> b\n", 4, "> a\n>\n>x|\n>\n> b\n"),
        ("> a\n> \n> b\n", 4, "> a\n> \n> x|\n>\n> b\n"),
        ("> > a\n> >\n", 6, "> > a\n> >\n> >x|\n"),
        ("> > a\r\n> >\r\n", 8, "> > a\r\n> >\r\n> >x|\r\n"),
        (">\n> b\n", 0, ">x|\n>\n> b\n"),
        ("> a\n\n> b\n", 4, "> a\n\nx|\n\n> b\n"),
    ] {
        let mut rt = open_at(source, at);
        press(&mut rt, Key::Text("x".to_owned()));
        assert_eq!(shown(&rt), after, "{source:?} at {at}");
    }
}
