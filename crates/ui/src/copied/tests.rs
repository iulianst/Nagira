//! Headless tests of the button that copies code, in Read mode.

use rune::clipboard::MemoryClipboard;
use rune::{CopyError, Key, KeyEvent, Mods, PaintCommand, Runtime};

use super::*;
use crate::document::Document;
use crate::mode::Mode;
use crate::tests::helpers::{centre, env, settle, state_of};
use crate::view::code_head::tests::heads;
use crate::{poll, show_mode, view};

/// How long a frame takes, in seconds.
const FRAME: f64 = 0.016;

/// The page of `markdown`, with the `poll` of the app.
fn shown(markdown: &str) -> (Runtime<State>, MemoryClipboard) {
    let mut rt = Runtime::new(state_of(markdown), view, (900.0, 700.0), env());
    rt.poll = Some(poll);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    settle(&mut rt);
    (rt, board)
}

/// The text on the clipboard.
fn on(board: &MemoryClipboard) -> Option<String> {
    let content = board.content()?;
    Some(content.text().to_owned())
}

/// Clicks the icon of the block at `index`.
fn click_icon(rt: &mut Runtime<State>, index: usize) {
    let (x, y) = centre(heads(rt)[index].copy);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Which blocks show that they were copied, from top to bottom.
fn marks(rt: &Runtime<State>) -> Vec<bool> {
    let s = &rt.state;
    let starts = s.items.iter().filter_map(|item| match item {
        Item::Row(row) if is_code(row.role) => Some(row.source.start),
        _ => None,
    });
    starts
        .map(|start| s.is_copied(CodeAt::Item(start)))
        .collect()
}

#[test]
fn the_icon_copies_the_code() {
    for (markdown, code) in [
        ("```rust\nlet a;\n  b\n```", "let a;\n  b"),
        ("- a\n\n  ```rust\n  let a;\n    b\n  ```\n", "let a;\n  b"),
        ("> ```rust\r\n> let a;\r\n>   b\r\n> ```", "let a;\n  b"),
        ("---\r\na: 1\r\nb: 2\r\n---\r\n", "a: 1\nb: 2"),
        ("---\ra: 1\rb: 2\r---\r", "a: 1\nb: 2"),
        ("```mermaid\ngraph LR\n???\n```\n", "graph LR\n???"),
        ("```math\n\\frac{a}{\n```\n", "\\frac{a}{"),
        ("    a\n\n      b", "a\n\n  b"),
        ("<div>\n a\n</div>", "<div>\n a\n</div>"),
        ("- ```\n  a\n  ```\n", "a"),
        ("```\na\n\n\n```", "a\n\n"),
    ] {
        let (mut rt, board) = shown(markdown);
        click_icon(&mut rt, 0);
        assert_eq!(on(&board).as_deref(), Some(code), "{markdown:?}");
        assert_eq!(marks(&rt), [true], "{markdown:?}");
    }
}

#[test]
fn the_keyboard_copies_the_code() {
    for key in [Key::Enter, Key::Text(" ".into())] {
        let (mut rt, board) = shown("```\na\n```\n");
        let is_focused = |rt: &Runtime<State>| {
            let elements = rt.elements();
            let focused = elements.iter().find(|e| e.focused);
            focused.is_some_and(|e| e.key.as_deref() == Some("copy-0"))
        };
        let press = |rt: &mut Runtime<State>, key: Key| {
            let mods = Mods::default();
            rt.key(KeyEvent { key, mods });
            settle(rt);
        };
        let tabs = (0..60).find(|_| {
            press(&mut rt, Key::Tab);
            is_focused(&rt)
        });
        assert!(tabs.is_some(), "Tab does not reach the button");
        press(&mut rt, key);
        assert_eq!(on(&board).as_deref(), Some("a"));
        assert!(is_focused(&rt));
    }
}

#[test]
fn an_empty_block_copies_nothing() {
    for markdown in ["```\n```", "```rust", "```\n\n```", "> ```\n"] {
        let (mut rt, board) = shown(markdown);
        rt.update(|_, tx| tx.copy("old"));
        settle(&mut rt);
        click_icon(&mut rt, 0);
        assert_eq!(on(&board).as_deref(), Some("old"), "{markdown:?}");
        assert_eq!(marks(&rt), [false], "{markdown:?}");
        assert_eq!(rt.next_wake(), None);
    }
}

/// Presses the icon without a clipboard, so that the test answers for it. Gives the number of the copy.
fn ask(rt: &mut Runtime<State>) -> u64 {
    rt.update(|s, tx| copy_code(s, tx, CodeAt::Item(0)));
    let write = rt.take_copy_request().expect("a copy");
    write.id().expect("one that is answered")
}

fn without_clipboard(markdown: &str) -> Runtime<State> {
    let mut rt = Runtime::new(state_of(markdown), view, (900.0, 700.0), env());
    rt.poll = Some(poll);
    settle(&mut rt);
    rt
}

#[test]
fn a_failed_copy_shows_nothing() {
    let mut rt = without_clipboard("```\na\n```");
    let id = ask(&mut rt);
    settle(&mut rt);
    assert_eq!(marks(&rt), [false], "before the answer");
    assert!(rt.complete_copy(id, Err(CopyError::Failed("no".into()))));
    settle(&mut rt);
    assert_eq!(marks(&rt), [false]);
    assert_eq!(rt.take_announcements(), []);
    assert_eq!(rt.next_wake(), None);
}

#[test]
fn the_check_mark_is_drawn() {
    let (mut rt, _board) = shown("```\na\n```\n\n```\nb\n```");
    let mut icons = || {
        let snapshot = rt.frame_snapshot(0.0).snapshot;
        let elements = rt.elements();
        let icon = |command: &PaintCommand| match command {
            PaintCommand::Icon {
                element_index: Some(at),
                name,
                ..
            } => {
                let button = elements[*at].parent?;
                let key = elements[button].key.as_deref()?;
                key.starts_with("copy-").then(|| name.to_string())
            }
            _ => None,
        };
        let icons: Vec<String> = snapshot.commands.iter().filter_map(icon).collect();
        click_icon(&mut rt, 0);
        icons
    };
    assert_eq!(icons(), ["lucide-copy", "lucide-copy"]);
    assert_eq!(icons(), ["lucide-check", "lucide-copy"]);
}

#[test]
fn the_check_mark_goes_after_two_seconds() {
    let (mut rt, board) = shown("```\na\n```\n\n```\nb\n```");
    let run = |rt: &mut Runtime<State>, seconds: f64| {
        let end = rt.clock() + seconds;
        while rt.clock() < end {
            rt.frame(FRAME);
        }
    };
    click_icon(&mut rt, 0);
    assert_eq!(marks(&rt), [true, false]);
    run(&mut rt, 1.0);
    assert_eq!(marks(&rt), [true, false]);
    click_icon(&mut rt, 1);
    assert_eq!(on(&board).as_deref(), Some("b"));
    assert_eq!(marks(&rt), [false, true]);
    // The wake for the first block is over then, and changes nothing.
    run(&mut rt, 1.7);
    assert_eq!(marks(&rt), [false, true]);
    run(&mut rt, 0.4);
    assert_eq!(marks(&rt), [false, false]);
    settle(&mut rt);
    assert_eq!(rt.next_wake(), None);
    assert!(!rt.frame(FRAME), "the page is still");
}

#[test]
fn a_new_page_has_no_check_mark() {
    let changes: [fn(&mut State, &mut Tx); 3] = [
        |s, _| s.items_revision += 1,
        |s, tx| show_mode(s, tx, Mode::Read),
        |s, tx| show_mode(s, tx, Mode::Edit),
    ];
    for change in changes {
        let mut rt = without_clipboard("```\na\n```");
        rt.state.doc = Some(Document::from_text("```\na\n```", false));
        for is_answered_first in [true, false] {
            let id = ask(&mut rt);
            if is_answered_first {
                assert!(rt.complete_copy(id, Ok(())));
                settle(&mut rt);
                assert_eq!(marks(&rt), [true]);
                rt.update(change);
            } else {
                rt.update(change);
                assert!(rt.complete_copy(id, Ok(())));
            }
            settle(&mut rt);
            assert_eq!(marks(&rt), [false]);
        }
    }
}

#[test]
fn a_copy_is_announced() {
    let (mut rt, _board) = shown("```\na\n```");
    for _ in 0..2 {
        click_icon(&mut rt, 0);
        let said = ("Copied".to_owned(), LiveRegion::Polite);
        assert_eq!(rt.take_announcements(), [said]);
    }
}
