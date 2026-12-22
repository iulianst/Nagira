//! Trial A: a paragraph written over several lines, shown as one.

mod common;

use common::*;
use edit_trial_spike::page::Others;
use edit_trial_spike::wrapped::{Wrapped, copy};
use rune::{Block, Key};

/// Source, and the text its field shows with no caret in it.
const CASES: &[(&str, &str)] = &[
    ("one two\nthree four\nfive\n", "one two three four five"),
    (
        "one two\r\nthree four\r\nfive\r\n",
        "one two three four five",
    ),
    ("one two\rthree four\rfive\r", "one two three four five"),
    ("one\ntwo\r\nthree\rfour\n", "one two three four"),
    ("one **two\nthree** four\n", "one two three four"),
    ("één\n  twée 日本\n    drie\n", "één twée 日本 drie"),
    ("> one\n> two\nthree\n", "one two three"),
    ("> one\r\n> two\r\n", "one two"),
    ("- one\n  two\n- three\n", "one two\nthree"),
    ("one  \ntwo\nthree\n", "one  \ntwo three"),
    ("one  \r\ntwo\r\nthree\r\n", "one  \ntwo three"),
    ("```\r\na\r\nb\r\n```\r\n", "a\nb\n"),
];

#[test]
fn the_copy_has_the_offsets_of_the_source() {
    for (source, _) in CASES {
        let text = copy(source).text;
        assert_eq!(text.len(), source.len(), "{source:?}");
        for at in 0..=source.len() {
            assert_eq!(
                text.is_char_boundary(at),
                source.is_char_boundary(at),
                "{source:?}"
            );
        }
    }
}

#[test]
fn a_wrapped_paragraph_shows_as_one_line_of_text() {
    for (source, shown) in CASES {
        let block = Wrapped::new(source);
        assert_eq!(block.source(), *source);
        assert_eq!(block.edit.display_plain(), *shown, "{source:?}");
    }
}

#[test]
fn a_joined_line_has_no_block_style() {
    let block = Wrapped::new("- one\n  two\n- three\n");
    assert_eq!(block.overlay.blocks, [Block::Bullet(0), Block::Bullet(0)]);
}

#[test]
fn it_draws_as_the_same_paragraph_written_on_one_line() {
    let pairs = [
        (
            "Lorem ipsum dolor **sit amet,\nconsectetur** adipiscing elit, sed do\neiusmod `tempor` incididunt.\n",
            "Lorem ipsum dolor **sit amet, consectetur** adipiscing elit, sed do eiusmod `tempor` incididunt.\n",
        ),
        (
            "> Lorem ipsum dolor sit amet,\r\n> consectetur adipiscing elit, sed do\r\n> eiusmod tempor.\r\n",
            "> Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor.\n",
        ),
        (
            "- Lorem ipsum dolor sit amet,\n  consectetur adipiscing elit, sed do\n  eiusmod tempor.\n",
            "- Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor.\n",
        ),
    ];
    for (wrapped, single) in pairs {
        let mut a = open(wrapped, Others::ReadOnly);
        let mut b = open(single, Others::ReadOnly);
        assert_eq!(field_rect(&a, 0), field_rect(&b, 0), "{wrapped:?}");
        let (a, b) = (pixels(&mut a), pixels(&mut b));
        assert!(ink(&a) > 500, "something is drawn");
        assert_eq!(difference(&a, &b), None, "{wrapped:?}");
    }
}

/// The places the caret stops at, by pressing Right from the start.
fn stops(source: &str) -> Vec<usize> {
    let mut rt = open(source, Others::ReadOnly);
    put_caret(&mut rt, 0, 0);
    let mut stops = vec![0];
    loop {
        press(&mut rt, Key::Right);
        let at = rt.state.blocks[0].text.edit.range().1;
        if stops.last() == Some(&at) {
            return stops;
        }
        assert!(stops.last() < Some(&at), "{source:?}: {stops:?} then {at}");
        stops.push(at);
        assert!(stops.len() < 500, "{source:?}: the caret does not end");
    }
}

const PLAIN: &[&str] = &[
    "one two\nthree\n",
    "one two\r\nthree\r\n",
    "one two\rthree\r",
    "één\n   日本\n",
    "> one\n> two\n",
    "> one\r\n> two\r\n",
];

#[test]
fn the_arrows_stop_once_at_each_character() {
    for source in PLAIN {
        let shown = Wrapped::new(source).edit.display_plain().chars().count();
        let stops = stops(source);
        println!("{source:?}: {stops:?}");
        assert_eq!(stops.len(), shown + 1, "{source:?}: {stops:?}");
    }
}

#[test]
fn a_typed_character_goes_where_the_caret_is_and_nothing_else_changes() {
    for source in PLAIN {
        for at in stops(source) {
            let mut rt = open(source, Others::ReadOnly);
            put_caret(&mut rt, 0, at);
            press(&mut rt, Key::Text("X".into()));
            let now = rt.state.source();
            let put = now.find('X').expect("typed");
            assert_eq!(
                now.replacen('X', "", 1),
                *source,
                "{source:?} at {at}: {now:?}"
            );
            assert!(!now.contains("\rX\n"), "{source:?} at {at}: {now:?}");
            println!("{source:?} at {at}: put at {put}");
            let edit = &rt.state.blocks[0].text.edit;
            assert_eq!(edit.text.len(), rt.state.blocks[0].text.body().len());
        }
    }
}

#[test]
fn a_space_typed_beside_a_line_break_stays_on_the_side_of_the_caret() {
    for (at, expected) in [(3, "one \ntwo\n"), (4, "one\n two\n")] {
        let mut rt = open("one\ntwo\n", Others::ReadOnly);
        put_caret(&mut rt, 0, at);
        press(&mut rt, Key::Text(" ".into()));
        assert_eq!(rt.state.source(), expected, "at {at}");
    }
}

#[test]
fn deleting_the_space_of_a_line_break_deletes_all_of_the_break() {
    for (source, expected) in [
        ("one\ntwo\n", "onetwo\n"),
        ("one\r\ntwo\r\n", "onetwo\r\n"),
        ("one\rtwo\r", "onetwo\r"),
        ("> one\r\n> two\r\n", "> onetwo\r\n"),
        ("one\n   two\n", "onetwo\n"),
    ] {
        let two = source.find("two").expect("two");
        let one = source.find("one").expect("one") + 3;
        for (at, key) in [(two, Key::Backspace), (one, Key::Delete)] {
            let mut rt = open(source, Others::ReadOnly);
            put_caret(&mut rt, 0, at);
            press(&mut rt, key.clone());
            assert_eq!(rt.state.source(), expected, "{source:?} {key:?}");
        }
    }
}

#[test]
fn a_click_on_a_character_puts_the_caret_there() {
    check_clicks(
        "Lorem ipsum dolor sit amet,\nconsectetur adipiscing elit, sed do\neiusmod tempor incididunt.\n",
    );
}

#[test]
fn a_click_works_with_crlf_and_an_indent() {
    check_clicks(
        "Lorem ipsum dolor sit amet,\r\n  consectetur adipiscing elit, sed do\r\neiusmod tempor.\r\n",
    );
}

#[test]
fn a_click_works_in_a_quote() {
    check_clicks(
        "> Lorem ipsum dolor sit amet,\n> consectetur adipiscing elit, sed do\n> eiusmod tempor.\n",
    );
}

/// Clicks at each place the caret stops, and checks that the caret is there after the click.
fn check_clicks(source: &str) {
    let mut checked = 0;
    for at in stops(source) {
        let mut rt = open(source, Others::ReadOnly);
        put_caret(&mut rt, 0, at);
        let [x, y, _, h] = rt.input_caret("block-0").expect("a caret");
        let (x, y) = (x + 0.5, y + h / 2.0);
        // Away from the place first, so that the click has to move the caret.
        rt.update(|page, _| page.blocks[0].text.edit.set_caret(0));
        // Long enough after the last click not to make a double-click.
        rt.frame(2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        let edit = &rt.state.blocks[0].text.edit;
        let map = edit.display_map();
        let caret = edit.range().1;
        assert_eq!(
            map.model_to_display(caret),
            map.model_to_display(at),
            "{source:?}: expected {at}, clicked {caret}"
        );
        checked += 1;
    }
    assert!(checked > 60);
}

/// Not a fault of the field: these characters mean something at the start of a line of the source,
/// even where the line is shown in the middle of a paragraph.
#[test]
fn a_marker_typed_after_a_shown_line_break_ends_the_paragraph() {
    let mut rt = open("one\ntwo\n", Others::ReadOnly);
    put_caret(&mut rt, 0, 4);
    press(&mut rt, Key::Text("-".into()));
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.source(), "one\n- two\n");
    assert_eq!(rt.state.blocks[0].text.edit.text, "one\n- two");
    assert_eq!(rt.state.blocks[0].text.edit.range(), (6, 6));
}

#[test]
fn moving_the_caret_never_changes_the_document() {
    let mut changed = Vec::new();
    for source in [
        "one\n",
        "> one\n",
        "> one\n\nnext\n",
        "- one\n",
        "1. one\n",
        "# one\n",
        "```\none\n```\n",
        "```\none\n```\n\nnext\n",
    ] {
        for key in [
            Key::Right,
            Key::Down,
            Key::Left,
            Key::Up,
            Key::Home,
            Key::End,
        ] {
            let mut rt = open(source, Others::ReadOnly);
            let end = rt.state.blocks[0].text.body().len();
            let start = if matches!(key, Key::Right | Key::Down | Key::End) {
                end
            } else {
                0
            };
            put_caret(&mut rt, 0, start);
            press(&mut rt, key.clone());
            press(&mut rt, key.clone());
            if rt.state.source() != source {
                changed.push((source, key, rt.state.source()));
            }
        }
    }
    assert!(changed.is_empty(), "{changed:#?}");
}
