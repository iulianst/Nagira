//! Typing the text of a box or an arrow.

use nagira_core::history::StepKind;
use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::a11y::{Action, ActionData};
use rune::{Ime, Key, KeyPlatform, PhysicalInput, Runtime};

use super::super::input::tests::{editing, files, save};
use super::super::keys::tests::{press, press_with, shift};
use super::super::mouse::tests::clicks;
use super::super::on_block::tests::{go, letter, place, repeat};
use super::super::tests::{assert_focused, click_at, field_rect, page, rect_of, text};
use super::draw::part_in;
use super::tests::{click_part, drawn, drawn_in, part_of, part_rect, tall_chart, wait};
use super::*;
use crate::diagrams::{Seen, allows, text_font};
use crate::document::undo::Way;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, has_text, primary, settle};

const UNWRITABLE: &str = "This text cannot be written in a flowchart.";
const TOO_LARGE: &str = "This would make the diagram too large.";

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\nflowchart LR\n{code}\n```\n\nb\n")
}

/// The page of a chart with this code as piece 1, with a part of it selected.
fn selected(code: &str, part: ChartPart) -> Runtime<State> {
    let mut rt = drawn(&document(code));
    click_part(&mut rt, 1, part);
    rt
}

/// The same with its text open, and the caret at its end.
fn opened(code: &str, part: ChartPart) -> Runtime<State> {
    let mut rt = selected(code, part);
    press(&mut rt, Key::Enter);
    assert!(page(&rt).is_text_open(), "{code}");
    rt
}

fn own_key(rt: &Runtime<State>) -> String {
    page(rt).active_key()
}

/// The text of the field, with `|` at the caret, or `[` and `]` around what is selected.
fn field(rt: &Runtime<State>) -> String {
    let edit = &page(rt).active.edit;
    let mut shown = edit.text.clone();
    let (from, to) = edit.range();
    if from == to {
        shown.insert(from, '|');
    } else {
        shown.insert(to, ']');
        shown.insert(from, '[');
    }
    shown
}

fn compose(rt: &mut Runtime<State>, draft: &str) {
    let caret = (!draft.is_empty()).then_some((draft.len(), draft.len()));
    rt.ime(Ime::Preedit(draft.into(), caret, Vec::new()));
    settle(rt);
}

fn commit(rt: &mut Runtime<State>, written: &str) {
    rt.ime(Ime::Commit(written.into()));
    settle(rt);
}

fn announced(rt: &mut Runtime<State>) -> Vec<String> {
    let said = rt.take_announcements();
    said.into_iter().map(|(text, _)| text).collect()
}

/// The code before, the part, whether its text is open, and each key with the code after it.
type Row = (
    &'static str,
    ChartPart,
    bool,
    &'static [(&'static str, &'static str)],
);

const ROWS: [Row; 14] = [
    (
        "A --> B",
        Box(1),
        false,
        &[("H", "A --> B[BH]"), ("i", "A --> B[BHi]")],
    ),
    (
        "A --> B[Hi]",
        Box(1),
        false,
        &[("N", "A --> B[HiN]"), ("o", "A --> B[HiNo]")],
    ),
    (
        "A --> B[Hi]",
        Box(1),
        true,
        &[(" ", "A --> B[Hi]"), ("x", "A --> B[Hi x]")],
    ),
    ("A --> B", Box(1), true, &[("x", "A --> B[Bx]")]),
    (
        "A --> B[C:]",
        Box(1),
        true,
        &[("\\", "A --> B[\"C:#92;\"]"), ("n", "A --> B[\"C:#92;n\"]")],
    ),
    (
        "A --> B[Hi]",
        Box(1),
        true,
        &[("<-", "A --> B[H]"), ("<-", "A --> B[\" \"]")],
    ),
    (
        "A[\"f(x)\"] --> B",
        Box(0),
        true,
        &[("!", "A[\"f(x)!\"] --> B")],
    ),
    (
        "A{Go}",
        Box(0),
        false,
        &[("]", "A{\"Go]\"}"), ("|", "A{\"Go]|\"}")],
    ),
    (
        "A[Go]",
        Box(0),
        true,
        &[("日", "A[Go日]"), ("本", "A[Go日本]")],
    ),
    (
        "A -->|\"(x)\"| B",
        Arrow(0),
        true,
        &[
            ("\\", "A -->|\"(x)#92;\"| B"),
            ("t", "A -->|\"(x)#92;t\"| B"),
        ],
    ),
    (
        "A --> B",
        Arrow(0),
        false,
        &[("y", "A -->|y| B"), ("e", "A -->|ye| B")],
    ),
    (
        "A -- yes --> B",
        Arrow(0),
        true,
        &[(" ", "A -- yes --> B"), ("x", "A -- yes x --> B")],
    ),
    (
        "A -.->|y| B",
        Arrow(0),
        true,
        &[("<-", "A -.-> B"), ("n", "A -.->|n| B")],
    ),
    (
        "A --> B ==> C",
        Arrow(1),
        true,
        &[
            ("]", "A --> B ==>|\"]\"| C"),
            ("x", "A --> B ==>|\"]x\"| C"),
        ],
    ),
];

#[test]
fn key_by_key_in_all_surroundings() {
    for (start, blank, fence, ending) in [
        ("", "", "```", "\n"),
        ("> ", ">", "```", "\n"),
        ("  ", "", "~~~~", "\n"),
        ("> > ", "> >", "```", "\n"),
        ("", "", "```", "\r\n"),
        ("  ", "", "```", "\r\n"),
        ("> ", ">", "~~~", "\r\n"),
    ] {
        let around = |code: &str| {
            let first = if start == "  " { "- " } else { start };
            let mut lines = vec![format!("{first}a"), blank.to_owned()];
            let open = format!("{fence}mermaid");
            let inside = [&*open, "flowchart LR", "%% a note  ", code, "", fence];
            lines.extend(inside.map(|line| {
                if line.is_empty() {
                    blank.to_owned()
                } else {
                    format!("{start}{line}")
                }
            }));
            lines.extend([blank.to_owned(), format!("{start}b"), String::new()]);
            lines.join(ending)
        };
        for (code, part, is_open, keys) in ROWS {
            let mut rt = drawn(&around(code));
            click_part(&mut rt, 1, part);
            if is_open {
                press(&mut rt, Key::Enter);
            }
            for (key, expected) in keys {
                if *key == "<-" {
                    press(&mut rt, Key::Backspace);
                } else {
                    letter(&mut rt, key);
                }
                assert_eq!(text(&rt), around(expected), "{key:?} in {code}");
                assert_eq!(part_of(&rt, 1), Some(part), "{key:?} in {code}");
                assert!(page(&rt).is_text_open(), "{key:?} in {code}");
                assert_focused(&rt, code);
            }
            wait(&mut rt);
            assert_focused(&rt, "once it is drawn");
            while steps(&rt, Way::Undo) > 0 {
                go(&mut rt, Way::Undo);
            }
            assert_eq!(text(&rt), around(code), "undone");
        }
    }
}

#[test]
fn typing_is_one_step() {
    let mut rt = selected("A[One] --> B", Box(0));
    for sign in ["T", "w", "o", " ", "x"] {
        letter(&mut rt, sign);
    }
    wait(&mut rt);
    let doc = |rt: &Runtime<State>| rt.state.doc.as_ref().expect("a document").steps(Way::Undo);
    assert_eq!(doc(&rt), [StepKind::Typing]);
    press(&mut rt, Key::Left);
    letter(&mut rt, "y");
    assert_eq!(text(&rt), document("A[OneTwo yx] --> B"));
    assert_eq!(doc(&rt), [StepKind::Typing; 2]);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    assert_eq!(steps(&rt, Way::Undo), 3, "deleting is one of its own");
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Enter);
    letter(&mut rt, "z");
    assert_eq!(steps(&rt, Way::Undo), 4, "opened again");
    for code in ["A[OneTwox]", "A[OneTwo yx]", "A[OneTwo x]", "A[One]"] {
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), document(&format!("{code} --> B")));
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
        assert!(page(&rt).is_text_open());
    }
    for _ in 0..4 {
        go(&mut rt, Way::Redo);
    }
    assert_eq!(text(&rt), document("A[OneTwoxz] --> B"));
}

#[test]
fn undo_takes_back_only_the_blanks_that_wait() {
    let mut rt = opened("A[One]", Box(0));
    letter(&mut rt, "x");
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Enter);
    letter(&mut rt, " ");
    assert_eq!(field(&rt), "Onex |");
    assert!(crate::undo::can_go(&rt.state, Way::Undo));
    go(&mut rt, Way::Undo);
    assert_eq!(field(&rt), "Onex|");
    assert_eq!(text(&rt), document("A[Onex]"));
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document("A[One]"));
}

#[test]
fn a_composed_text_waits() {
    for is_open in [false, true] {
        let mut rt = selected("A[One] --> B", Box(0));
        if is_open {
            press(&mut rt, Key::Enter);
            rt.key(primary('a'));
            settle(&mut rt);
        }
        for draft in ["に", "にほ"] {
            compose(&mut rt, draft);
            assert_eq!(text(&rt), document("A[One] --> B"));
            assert!(page(&rt).is_text_open());
            let elements = rt.elements();
            let own = elements.iter().find(|e| e.focused).expect("a field");
            assert_eq!(own.key.as_deref(), Some(&*own_key(&rt)));
            let start = if is_open { "" } else { "One" };
            assert_eq!(
                page(&rt).shown_text(),
                format!("{start}{draft}"),
                "it is seen"
            );
        }
        commit(&mut rt, "日本");
        let start = if is_open { "" } else { "One" };
        assert_eq!(text(&rt), document(&format!("A[{start}日本] --> B")));
        assert_eq!(field(&rt), format!("{start}日本|"));
        assert_eq!(steps(&rt, Way::Undo), 1);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), document("A[One] --> B"));
        // A cancelled one.
        wait(&mut rt);
        rt.key(primary('a'));
        settle(&mut rt);
        compose(&mut rt, "に");
        compose(&mut rt, "");
        assert_eq!(text(&rt), document("A[One] --> B"));
        assert_eq!(steps(&rt, Way::Undo), 0);
        assert_eq!(field(&rt), "[One]");
        assert!(page(&rt).is_text_open());
        letter(&mut rt, "x");
        assert_eq!(text(&rt), document("A[x] --> B"));
    }
}

#[test]
fn a_click_and_undo_write_what_is_composed() {
    let mut rt = selected("A[One] --> B[Two]", Box(0));
    compose(&mut rt, "家");
    let (x, y) = centre(part_rect(&rt, 1, Box(1)));
    click_at(&mut rt, x, y);
    wait(&mut rt);
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[One家] --> B[Two]"));
    let (x, y) = centre(field_rect(&rt, 2));
    compose(&mut rt, "家");
    click_at(&mut rt, x, y);
    assert_eq!(text(&rt), document("A[One家家] --> B[Two]"));
    assert_eq!(place(&rt), Where::Piece(2));
    let mut rt = selected("A[One] --> B[Two]", Box(0));
    compose(&mut rt, "家");
    rt.key(primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[One] --> B[Two]"));
}

#[test]
fn a_refused_letter() {
    let mut rt = opened("A[x] --> B", Box(0));
    press(&mut rt, Key::Home);
    letter(&mut rt, "`");
    assert_eq!(text(&rt), document("A[`x] --> B"));
    press(&mut rt, Key::End);
    announced(&mut rt);
    letter(&mut rt, "`");
    assert_eq!(text(&rt), document("A[`x] --> B"));
    assert_eq!(field(&rt), "`x|");
    assert!(has_text(&rt, UNWRITABLE));
    assert_eq!(announced(&mut rt), [UNWRITABLE]);
    letter(&mut rt, "y");
    assert!(!has_text(&rt, UNWRITABLE));
    assert_eq!(text(&rt), document("A[`xy] --> B"));
}

#[test]
fn at_the_limit() {
    // With `A[` and `]` the line has 1,000 bytes.
    let long = "word ".repeat(199);
    let long = format!("{long}ab");
    let mut rt = opened(&format!("A[{long}]"), Box(0));
    letter(&mut rt, "c");
    assert_eq!(text(&rt), document(&format!("A[{long}]")));
    assert!(has_text(&rt, TOO_LARGE));
    assert!(field(&rt).ends_with("ab|"));
}

#[test]
fn a_text_that_would_make_too_many_dotted_lines() {
    // Each `-.->` counts, so the engine would not draw it.
    let mut lines: Vec<_> = (0..99).map(|n| format!("N{n} -.-> N{}", n + 1)).collect();
    lines.push("Z[Go]".to_owned());
    let code = lines.join("\n");
    let more = code.replace("[Go]", "[\"p -.-> q -.-> r\"]");
    assert!(allows(&code, 200) && !allows(&more, 200) && allows(&more, 100));
    let mut rt = drawn_in(&document(&code), (900.0, 700.0));
    let own = |rt: &Runtime<State>| {
        let code = code_of(text(rt), &page(rt).split.pieces, 1);
        read(&code, &LIMITS).expect("a chart").boxes().len() as u32 - 1
    };
    let last = Box(own(&rt));
    rt.update(move |s: &mut State, _| {
        s.on_page(|page, doc| {
            let id = page.ids[1];
            page.select_part(doc.text(), id, last);
        });
    });
    settle(&mut rt);
    let before = text(&rt).to_owned();
    commit(&mut rt, "p -.-> q -.-> r");
    assert_eq!(text(&rt), before);
}

#[test]
fn the_same_code_twice() {
    let block = "```mermaid\nflowchart LR\nA[One] --> B\n```\n";
    let mut rt = drawn(&format!("{block}\n{block}"));
    click_part(&mut rt, 1, Box(0));
    letter(&mut rt, "x");
    let changed = block.replace("One", "Onex");
    assert_eq!(text(&rt), format!("{block}\n{changed}"));
}

#[test]
fn a_second_click_opens() {
    let code = "A[Somewhere] --> B";
    let mut rt = selected(code, Box(0));
    assert_eq!(field(&rt), "Somewhere|");
    let x_of = |rt: &Runtime<State>, letters: usize| {
        let [left, top, width, height] = rect_of(rt, &own_key(rt));
        let share = rune::text::measure(&"Somewhere"[..letters], &[], text_font(false), None).0
            / rune::text::measure("Somewhere", &[], text_font(false), None).0;
        // The room behind the text is on both sides.
        let own = width - 4.0;
        (left + 2.0 + own * share, top + height / 2.0)
    };
    for letters in [3, 5] {
        let (x, y) = x_of(&rt, letters);
        click_at(&mut rt, x, y);
        assert!(page(&rt).is_text_open());
        let mut expected = "Somewhere".to_owned();
        expected.insert(letters, '|');
        assert_eq!(field(&rt), expected);
        assert_focused(&rt, "after a click");
    }
    // In the box, but beside its text.
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    click_at(&mut rt, left + 2.0, top + 4.0);
    assert_eq!(field(&rt), "|Somewhere");
    // Elsewhere closes it.
    let (x, y) = centre(part_rect(&rt, 1, Box(1)));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
    assert!(!page(&rt).is_text_open());
    // Two at once.
    rt.frame(2.0);
    let (x, y) = centre(part_rect(&rt, 1, Box(0)));
    clicks(&mut rt, (x, y), 2);
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(page(&rt).is_text_open());
    let (x, y) = centre(field_rect(&rt, 2));
    click_at(&mut rt, x, y);
    assert_eq!(place(&rt), Where::Piece(2));
    assert_eq!(text(&rt), document(code));
    assert_eq!(steps(&rt, Way::Undo), 0);
}

#[test]
fn a_key_while_the_button_is_down() {
    let mut rt = selected("A[One] --> B[Two] --> C[Three]", Box(1));
    rt.frame(2.0);
    let (x, y) = centre(part_rect(&rt, 1, Box(1)));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    settle(&mut rt);
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[One]\nC[Three]"));
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(!page(&rt).is_text_open(), "the press was on another box");
}

#[test]
fn each_key_in_an_open_text() {
    let code = "A[\"One<br>Two\"] --> B";
    let plain = rune::Mods::default();
    let control = rune::Mods {
        cmd: true,
        ctrl: true,
        ..plain
    };
    let command = rune::Mods {
        cmd: true,
        logo: true,
        ..plain
    };
    let option = rune::Mods { alt: true, ..plain };
    let both = [KeyPlatform::Windows, KeyPlatform::Mac];
    let [windows, mac] = both.map(|platform| [platform]);
    // On a Mac, Home and End go to the ends of the text, and Command with an arrow to those of the line.
    let ways: [(&[KeyPlatform], Key, rune::Mods, &str); 19] = [
        (&both, Key::Left, plain, "One\nTw|o"),
        (&both, Key::Right, plain, "One\nTwo|"),
        (&both, Key::Up, plain, "One|\nTwo"),
        (&both, Key::Down, plain, "One\nTwo|"),
        (&both, Key::End, plain, "One\nTwo|"),
        (&both, Key::PageUp, plain, "One\nTwo|"),
        (&both, Key::PageDown, plain, "One\nTwo|"),
        (&both, Key::Delete, plain, "One\nTwo|"),
        (&windows, Key::Home, plain, "One\n|Two"),
        (&windows, Key::Home, control, "|One\nTwo"),
        (&windows, Key::End, control, "One\nTwo|"),
        (&windows, Key::Left, control, "One\n|Two"),
        (&windows, Key::Right, control, "One\nTwo|"),
        (&mac, Key::Home, plain, "|One\nTwo"),
        (&mac, Key::Left, command, "One\n|Two"),
        (&mac, Key::Right, command, "One\nTwo|"),
        (&mac, Key::Up, command, "|One\nTwo"),
        (&mac, Key::Down, command, "One\nTwo|"),
        (&mac, Key::Left, option, "One\n|Two"),
    ];
    for (platforms, key, mods, expected) in ways {
        for platform in platforms {
            let what = format!("{platform:?} {key:?} {mods:?}");
            let mut rt = opened(code, Box(0));
            rt.set_key_platform(*platform);
            press_with(&mut rt, key.clone(), mods);
            assert_eq!(field(&rt), expected, "{what}");
            assert!(page(&rt).is_text_open(), "{what}");
            assert_eq!(text(&rt), document(code), "{what}");
        }
    }
    let mut rt = opened(code, Box(0));
    for key in [Key::Home, Key::Up, Key::Up, Key::Left, Key::Backspace] {
        press(&mut rt, key);
    }
    assert_eq!(field(&rt), "|One\nTwo");
    rt.key(primary('a'));
    settle(&mut rt);
    assert_eq!(field(&rt), "[One\nTwo]");
    press_with(&mut rt, Key::Left, shift());
    assert_eq!(
        part_of(&rt, 1),
        Some(Box(0)),
        "the selection is in the text"
    );
    assert_eq!(text(&rt), document(code));
    for key in [Key::Enter, Key::Escape] {
        press(&mut rt, key);
        assert!(!page(&rt).is_text_open());
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
        assert_focused(&rt, "closed");
        press(&mut rt, Key::Enter);
        assert!(page(&rt).is_text_open());
    }
    // A key that is held closes it and does not open it again.
    press(&mut rt, Key::Escape);
    for _ in 0..3 {
        repeat(&mut rt, Key::Enter);
    }
    assert!(!page(&rt).is_text_open());
}

#[test]
fn delete_in_an_open_text() {
    for key in [Key::Backspace, Key::Delete] {
        let mut rt = opened("A[Hey] --> B", Box(0));
        if key == Key::Delete {
            press(&mut rt, Key::Home);
        }
        press(&mut rt, key.clone());
        for _ in 0..8 {
            repeat(&mut rt, key.clone());
        }
        assert_eq!(text(&rt), document("A[\" \"] --> B"), "only its letters");
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
        wait(&mut rt);
        letter(&mut rt, "x");
        assert_eq!(text(&rt), document("A[\"x\"] --> B"));
    }
}

#[test]
fn a_line_break_does_not_open_a_text() {
    // As Ctrl+O gives on a Mac.
    let mut rt = selected("A[One] --> B", Box(0));
    letter(&mut rt, "\n");
    assert_eq!(text(&rt), document("A[One] --> B"));
    assert_eq!(field(&rt), "One|");
    assert!(!page(&rt).is_text_open());
}

#[test]
fn a_part_without_a_text_does_not_open() {
    for (code, part) in [
        ("A@{ shape: start } --> B", Box(0)),
        ("A --> B@{ shape: fork }", Box(1)),
    ] {
        let mut rt = selected(code, part);
        press(&mut rt, Key::Enter);
        letter(&mut rt, "x");
        compose(&mut rt, "に");
        commit(&mut rt, "日");
        let (x, y) = centre(part_rect(&rt, 1, part));
        click_at(&mut rt, x, y);
        assert!(!page(&rt).is_text_open(), "{code}");
        assert_eq!(part_of(&rt, 1), Some(part), "{code}");
        assert_eq!(text(&rt), document(code));
        assert_eq!(steps(&rt, Way::Undo), 0);
    }
}

/// Checks that the field of a part is over its text in the picture, with as many lines.
fn assert_over(rt: &Runtime<State>, part: ChartPart, what: &str) {
    let code = code_of(text(rt), &page(rt).split.pieces, 1);
    let picture = rt.state.diagrams.picture(&code).expect("a picture");
    let places = picture.places.as_ref().expect("places");
    let first = places.boxes[0].as_ref().expect("a box");
    let rect = part_rect(rt, 1, Box(0));
    let scale = rect[2] / first.rect[2];
    let own = match part {
        Box(number) => &places.boxes[number as usize].as_ref().expect("a box").text,
        Arrow(number) => &places.arrows[number as usize].text,
    };
    let own = own.as_ref().expect("a text");
    let middle = [0, 1].map(|side| {
        let inside = own.rect[side] + own.rect[side + 2] / 2.0 - first.rect[side];
        rect[side] + inside * scale
    });
    let field = rect_of(rt, &own_key(rt));
    let (x, y) = centre(field);
    assert!(
        (x - middle[0]).abs() < 0.6 && (y - middle[1]).abs() < 0.6 + scale,
        "{what}: {field:?} is not over {middle:?}"
    );
    let font = text_font(matches!(part, Arrow(_)));
    let lines = (field[3] / (font.line_height * scale)).round() as usize;
    assert_eq!(lines, own.labels.len(), "{what}");
}

#[test]
fn the_field_is_over_its_box() {
    let start = "flowchart LR\nA[x] --> B";
    let wide = (0..12).map(|n| format!("\nA --> N{n}[A long name here]"));
    let wide = format!("flowchart TD\nA[x]{}", wide.collect::<String>());
    for (code, prefix, part) in [
        (start, "", Box(0)),
        (start, "> ", Box(0)),
        (&*wide, "", Box(0)),
        (start, "", Arrow(0)),
        (&*wide, "", Arrow(3)),
    ] {
        let lines = format!("a\n\n```mermaid\n{code}\n```\n\nb\n");
        let lines: Vec<_> = lines
            .lines()
            .map(|line| format!("{prefix}{line}\n"))
            .collect();
        let source = lines.concat();
        for zoom in [-5, 0, 20] {
            let mut rt = drawn_in(&source, (900.0, 2_000.0));
            rt.update(move |s, _| s.font_steps = zoom);
            settle(&mut rt);
            wait(&mut rt);
            rt.update(move |s: &mut State, _| {
                s.on_page(|page, doc| {
                    let id = page.ids[1];
                    page.select_part(doc.text(), id, part);
                });
            });
            settle(&mut rt);
            let long = "Some words that go on and on, to wrap at the width of a box.";
            for sign in long.chars() {
                letter(&mut rt, &sign.to_string());
                wait(&mut rt);
                if sign != ' ' {
                    assert_over(
                        &rt,
                        part,
                        &format!("zoom {zoom}, {prefix:?}, {:?}", field(&rt)),
                    );
                }
            }
        }
    }
}

#[test]
fn each_shape_has_its_field() {
    for own in [
        "A[Text]",
        "A(Text)",
        "A([Text])",
        "A[[Text]]",
        "A[(Text)]",
        "A((Text))",
        "A>Text]",
        "A{Text}",
        "A{{Text}}",
        "A[/Text/]",
        "A[\\Text\\]",
        "A[/Text\\]",
        "A[\\Text/]",
        "A(((Text)))",
        "A@{ shape: doc, label: \"Text\" }",
        "A@{ shape: cyl, label: \"Text\" }",
        "A[foo.bar]",
    ] {
        let mut rt = opened(&format!("{own} --> B"), Box(0));
        assert_over(&rt, Box(0), own);
        letter(&mut rt, "s");
        wait(&mut rt);
        assert_over(&rt, Box(0), own);
    }
}

#[test]
fn nothing_shows_twice() {
    let count = |rt: &Runtime<State>, shown: &str| {
        let elements = rt.elements();
        let shows = |e: &&rune::ElementInfo| e.text.as_deref() == Some(shown);
        elements.iter().filter(shows).count()
    };
    let mut rt = selected("A[One] --> B", Box(0));
    assert_eq!(count(&rt, "One"), 2, "the picture, and the clear field");
    press(&mut rt, Key::Enter);
    assert_eq!(count(&rt, "One"), 1);
    for (sign, now) in [("s", "Ones"), ("t", "Onest")] {
        letter(&mut rt, sign);
        assert_eq!((count(&rt, now), count(&rt, "One")), (1, 0));
        wait(&mut rt);
        assert_eq!((count(&rt, now), count(&rt, "One")), (1, 0));
    }
    press(&mut rt, Key::Escape);
    assert_eq!(count(&rt, "Onest"), 2);
}

#[test]
fn it_opens_between_any_two_signs() {
    for (shown, letters) in [
        ("a😀b", vec!["a", "😀", "b"]),
        ("e\u{301}x", vec!["e\u{301}", "x"]),
        ("日本語", vec!["日", "本", "語"]),
        ("שלום", vec!["ש", "ל", "ו", "ם"]),
    ] {
        let mut rt = opened(&format!("A[{shown}]"), Box(0));
        let mut at = shown.len();
        for sign in letters.iter().rev() {
            let own = &page(&rt).active.edit;
            assert_eq!(own.range(), (at, at), "{shown}");
            let key = if shown == "שלום" {
                Key::Right
            } else {
                Key::Left
            };
            press(&mut rt, key);
            at -= sign.len();
        }
        letter(&mut rt, "y");
        assert_eq!(text(&rt), document(&format!("A[y{shown}]")));
    }
}

#[test]
fn the_caret_of_the_document_stays() {
    let long = "word ".repeat(40);
    let code = format!("A[{}]", long.trim_end());
    let mut rt = opened(&code, Box(0));
    let at = document(&code).find("word").expect("the text") as u32;
    let check = |rt: &Runtime<State>, what: &str| {
        assert_eq!(page(rt).caret(), at, "{what}");
        assert_eq!(page(rt).ends().range(), nagira_core::ByteRange::new(at, at));
    };
    check(&rt, "open");
    for key in [Key::Left, Key::Home, Key::Up, Key::End, Key::Down] {
        press(&mut rt, key.clone());
        check(&rt, &format!("{key:?}"));
        press_with(&mut rt, key.clone(), shift());
        check(&rt, &format!("Shift and {key:?}"));
    }
    let (x, y) = centre(rect_of(&rt, &own_key(&rt)));
    click_at(&mut rt, x, y);
    check(&rt, "a click");
}

#[test]
fn a_tall_chart_does_not_scroll() {
    let mut rt = drawn(&tall_chart());
    click_part(&mut rt, 1, Box(0));
    rt.wheel_xy(400.0, 300.0, 0.0, -1000.0);
    settle(&mut rt);
    let before = part_rect(&rt, 1, Box(16));
    let (x, y) = centre(before);
    click_at(&mut rt, x, y);
    assert_eq!(part_rect(&rt, 1, Box(16)), before, "selected");
    press(&mut rt, Key::Enter);
    assert_eq!(part_rect(&rt, 1, Box(16)), before, "open");
    press(&mut rt, Key::Escape);
    assert_eq!(part_rect(&rt, 1, Box(16)), before, "closed");
    letter(&mut rt, "x");
    wait(&mut rt);
    let after = part_rect(&rt, 1, Box(16));
    assert!((after[1] - before[1]).abs() < 1.0, "{before:?} {after:?}");
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Escape);
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(part_rect(&rt, 1, Box(16)), after, "on the diagram");
}

#[test]
fn save_in_the_middle_of_a_word() {
    let before = document("A[One] --> B").replace('\n', "\r\n");
    let (file, _) = files("part-save", before.as_bytes());
    let mut rt = editing(&file);
    rt.state.diagrams.start(std::sync::Arc::new(|| {}));
    rt.update(|_, _| {});
    settle(&mut rt);
    wait(&mut rt);
    click_part(&mut rt, 1, Box(0));
    letter(&mut rt, "T");
    letter(&mut rt, "w");
    save(&mut rt);
    let saved = |file: &std::path::Path| std::fs::read_to_string(file).expect("reads");
    assert_eq!(saved(&file), before.replace("One", "OneTw"));
    assert_eq!(field(&rt), "OneTw|");
    assert_focused(&rt, "after the save");
    letter(&mut rt, "o");
    letter(&mut rt, " ");
    compose(&mut rt, "に");
    save(&mut rt);
    assert_eq!(saved(&file), before.replace("One", "OneTwo に"));
    assert_eq!(field(&rt), "OneTwo に|");
    letter(&mut rt, "x");
    assert_eq!(steps(&rt, Way::Undo), 3, "a save ends a step");
}

#[test]
fn a_tool_sets_the_text() {
    for is_open in [false, true] {
        let mut rt = selected("A[One] --> B", Box(0));
        if is_open {
            press(&mut rt, Key::Enter);
        }
        for (new, code) in [
            ("Two\r\nlines", "A[Two<br>lines] --> B"),
            ("(x)\\", "A[\"(x)#92;\"] --> B"),
        ] {
            let data = Some(ActionData::Value(new.into()));
            assert!(rt.accessibility_action(&own_key(&rt), Action::SetValue, data));
            settle(&mut rt);
            assert_eq!(text(&rt), document(code));
            assert_eq!(part_of(&rt, 1), Some(Box(0)));
        }
    }
}

#[test]
fn a_right_click_in_an_open_text_keeps_it() {
    let mut rt = opened("A[One] --> B", Box(0));
    rt.use_clipboard(&rune::clipboard::memory());
    let (x, y) = centre(rect_of(&rt, &own_key(&rt)));
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.016);
    rt.secondary_up(x, y);
    settle(&mut rt);
    assert_eq!(field(&rt), "O|ne", "the nearest letter, as with a click");
    rt.resolve_popup(Some("select-all")).expect("the menu");
    settle(&mut rt);
    assert_eq!(field(&rt), "[One]");
    letter(&mut rt, "s");
    assert_eq!(text(&rt), document("A[s] --> B"));
}

#[test]
fn a_marked_text_that_begins_as_the_old_one() {
    let all = |code: &str| {
        let mut rt = opened(code, Box(0));
        rt.key(primary('a'));
        settle(&mut rt);
        rt
    };
    let mut rt = all("A --> B");
    letter(&mut rt, "A");
    assert!(page(&rt).is_text_open());
    assert_eq!(field(&rt), "A|");
    assert_eq!(steps(&rt, Way::Undo), 0);
    letter(&mut rt, "b");
    assert_eq!(text(&rt), document("A[Ab] --> B"));
    // An input method writes all of it at once.
    let mut rt = all("A[日本] --> B");
    commit(&mut rt, "日本");
    letter(&mut rt, "x");
    assert_eq!(text(&rt), document("A[日本x] --> B"));
}

#[test]
fn a_task_is_checked_while_a_text_is_open() {
    let code = |mark: &str, own: &str| {
        format!("- [{mark}] a\n\n```mermaid\nflowchart LR\n{own} --> B\n```\n")
    };
    let mut rt = drawn(&code(" ", "A[One]"));
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Left);
    letter(&mut rt, "x");
    let id = page(&rt).ids[0];
    rt.update(move |s: &mut State, _| {
        s.on_page(|page, doc| page.toggle_box(doc, id));
    });
    settle(&mut rt);
    assert_eq!(text(&rt), code("x", "A[Onxe]"));
    assert_eq!(field(&rt), "Onx|e");
    letter(&mut rt, "y");
    assert_eq!(text(&rt), code("x", "A[Onxye]"));
}

#[test]
fn a_closed_text_is_never_seen_beside_the_drawing() {
    let mut rt = selected("A[One] --> B[Two]", Box(1));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    let left = code_of(text(&rt), &page(&rt).split.pieces, 1);
    rt.update(move |s: &mut State, _| s.diagrams.keep(std::iter::once(&*left)));
    // The last drawing lacks the box until the next one is there.
    go(&mut rt, Way::Undo);
    assert!(rt.state.diagrams.is_asking());
    assert_eq!(field(&rt), "Two|");
    let elements = rt.elements();
    let own = elements.iter().find(|e| e.focused).expect("a field");
    assert_eq!(own.text.as_deref(), Some("Two"));
    assert_eq!(own.text_color.map(|color| color.a), Some(0.0));
}

#[test]
fn a_caret_key_of_a_mac_does_not_open_a_text() {
    for sign in ["a", "b", "e", "f", "n", "p"] {
        let mut rt = selected("A[One] --> B", Box(0));
        rt.set_key_platform(rune::KeyPlatform::Mac);
        let control = rune::Mods {
            ctrl: true,
            ..rune::Mods::default()
        };
        press_with(&mut rt, Key::Text(sign.into()), control);
        assert!(!page(&rt).is_text_open(), "Control and {sign}");
        letter(&mut rt, "x");
        assert_eq!(text(&rt), document("A[Onex] --> B"), "Control and {sign}");
    }
}

#[test]
fn a_shaky_click_beside_an_open_text_keeps_it() {
    let mut rt = opened("A[One] --> B", Box(0));
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    rt.frame(2.0);
    rt.pointer_move(left + 2.0, top + 4.0);
    rt.pointer_down(left + 2.0, top + 4.0);
    settle(&mut rt);
    rt.pointer_move(left + 7.0, top + 5.0);
    settle(&mut rt);
    rt.pointer_up(left + 7.0, top + 5.0);
    settle(&mut rt);
    assert_eq!(field(&rt), "|One", "the nearest letter");
    letter(&mut rt, "x");
    assert_eq!(text(&rt), document("A[xOne] --> B"));
}

#[test]
fn a_drag_from_an_open_text_within_its_diagram_keeps_it() {
    let code = "A[One] --> B";
    let mut rt = opened(code, Box(0));
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    let other = centre(part_rect(&rt, 1, Box(1)));
    for ((x, y), expected) in [((left - 3.0, top + 4.0), "|One"), (other, "[One]")] {
        rt.frame(2.0);
        rt.pointer_move(left + 2.0, top + 4.0);
        rt.pointer_down(left + 2.0, top + 4.0);
        settle(&mut rt);
        rt.pointer_move(x, y);
        settle(&mut rt);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(field(&rt), expected);
        assert!(page(&rt).is_text_open());
    }
    assert_eq!(text(&rt), document(code));
}

#[test]
fn shift_and_a_click_beside_an_open_text_keep_it() {
    let mut rt = opened("A[One] --> B", Box(0));
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    rt.frame(2.0);
    rt.physical_input(PhysicalInput::Modifiers(shift()));
    click_at(&mut rt, left + 2.0, top + 4.0);
    rt.physical_input(PhysicalInput::Modifiers(rune::Mods::default()));
    assert_eq!(field(&rt), "[One]", "from the caret to the nearest letter");
    assert!(page(&rt).is_text_open());
}

#[test]
fn a_letter_while_the_button_is_down_and_the_mouse_moves() {
    let mut rt = selected("A[One] --> B", Box(0));
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    rt.frame(2.0);
    rt.pointer_move(left + 2.0, top + 4.0);
    rt.pointer_down(left + 2.0, top + 4.0);
    settle(&mut rt);
    letter(&mut rt, "T");
    wait(&mut rt);
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    rt.pointer_move(left + 8.0, top + 5.0);
    settle(&mut rt);
    rt.pointer_up(left + 8.0, top + 5.0);
    settle(&mut rt);
    letter(&mut rt, "w");
    assert_eq!(text(&rt), document("A[OneTw] --> B"));
}

#[test]
fn a_drag_from_below_to_an_open_text_selects_its_diagram() {
    let whole = "```mermaid\nflowchart LR\nA[One] --> B\n```";
    let mut rt = drawn(&format!("a\n\n{whole}"));
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    assert!(page(&rt).is_text_open());
    let [left, top, _, height] = part_rect(&rt, 1, Box(0));
    let below = top + height + 200.0;
    rt.frame(2.0);
    rt.pointer_move(left + 5.0, below);
    rt.pointer_down(left + 5.0, below);
    settle(&mut rt);
    rt.pointer_move(left + 5.0, top + 5.0);
    settle(&mut rt);
    let range = page(&rt).ends().range();
    assert_eq!(&text(&rt)[range.start as usize..range.end as usize], whole);
    rt.pointer_up(left + 5.0, top + 5.0);
    settle(&mut rt);
    assert!(!page(&rt).is_text_open());
    assert_eq!(place(&rt), Where::On(1));
}

#[test]
fn an_arrow_of_a_list_gets_a_text_of_its_own() {
    let mut rt = selected("A & B --> C", Arrow(1));
    letter(&mut rt, "n");
    letter(&mut rt, "o");
    assert_eq!(text(&rt), document("A & B\nA --> C\nB -->|no| C"));
    assert_eq!(part_of(&rt, 1), Some(Arrow(1)));
    assert_focused(&rt, "after a split");
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document("A & B --> C"));
    assert_eq!(part_of(&rt, 1), Some(Arrow(1)));
}

#[test]
fn an_arrow_without_a_text_has_its_field_on_its_line() {
    let mut rt = selected("A --> B\nA --> B", Arrow(1));
    let middle = |rt: &Runtime<State>| centre(part_rect(rt, 1, Arrow(1)));
    let is_there = |rt: &Runtime<State>, (x, y): (f32, f32)| {
        let (own_x, own_y) = centre(rect_of(rt, &own_key(rt)));
        (own_x - x).abs() < 1.0 && (own_y - y).abs() < 1.0
    };
    let at = middle(&rt);
    assert!(is_there(&rt, at), "selected");
    press(&mut rt, Key::Enter);
    assert!(is_there(&rt, at), "open");
    // While the drawing is late it stays there, and does not go to the other arrow with the same ends.
    letter(&mut rt, "x");
    assert!(is_there(&rt, at), "typed");
    wait(&mut rt);
    assert_over(&rt, Arrow(1), "drawn");
    assert_eq!(text(&rt), document("A --> B\nA -->|x| B"));
}

#[test]
fn an_arrow_beside_one_that_is_not_seen_keeps_its_place() {
    for code in ["A ~~~ B\nA --> B", "A ~~~ B\nA --> B\nA --> B"] {
        let mut rt = selected(code, Arrow(1));
        press(&mut rt, Key::Enter);
        let at = centre(rect_of(&rt, &own_key(&rt)));
        letter(&mut rt, "x");
        // The drawing is late.
        let now = centre(rect_of(&rt, &own_key(&rt)));
        assert!(
            (at.0 - now.0).abs() < 1.0 && (at.1 - now.1).abs() < 1.0,
            "{code}: {at:?}, {now:?}"
        );
    }
}

#[test]
fn an_arrow_that_came_back_is_not_taken_for_another_one() {
    let mut rt = selected("A --> B\nA --> B", Arrow(0));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    let code = code_of(text(&rt), &page(&rt).split.pieces, 1);
    let picture = rt.state.diagrams.picture(&code).expect("a picture");
    let seen = |is_old| Seen {
        picture: picture.clone(),
        is_old,
        failure: None,
    };
    let of_two = "flowchart LR\nA --> B\nA --> B";
    for number in [0, 1] {
        assert_eq!(part_in(&seen(true), Arrow(number), of_two), None);
    }
    let with_text = "flowchart LR\nA -->|x| B";
    assert_eq!(part_in(&seen(true), Arrow(0), with_text), Some(Arrow(0)));
}
