//! Headless tests of what the mouse and the keys do with the parts of a diagram.

use std::sync::Arc;
use std::time::{Duration, Instant};

use nagira_markdown::edit::TableEdit;
use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::{Ime, Key, Mods, PhysicalInput, PopupEntry, Runtime};

use super::super::commands::tests::{can_apply, run};
use super::super::keys::tests::{press, press_with, shift};
use super::super::mouse::tests::clicks;
use super::super::on_block::tests::{letter, place};
use super::super::tests::{assert_focused, click_at, field_rect, page, rect_of, state, text};
use super::*;
use crate::changes::poll;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::files::Loaded;
use crate::mode::Mode;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, click, drag, env, primary, settle, text_rect};
use crate::{show_mode, view};

const WINDOW: (f32, f32) = (900.0, 700.0);

/// The chart is piece 1.
const CHART: &str = "a\n\n```mermaid\nflowchart LR\nA[One] -->|yes| B{Two}\nB --> C\n```\n\nb\n";

/// How long a test waits for a drawing.
const LONG: Duration = Duration::from_secs(20);

/// The page of `text` in a window of this size with its diagrams drawn, and the caret at the start.
pub(in crate::page) fn drawn_in(text: &str, size: (f32, f32)) -> Runtime<State> {
    let mut s = state(text, 0);
    s.diagrams.start(Arc::new(|| {}));
    let mut rt = Runtime::new(s, view, size, env());
    settle(&mut rt);
    wait(&mut rt);
    rt
}

pub(in crate::page) fn drawn(text: &str) -> Runtime<State> {
    drawn_in(text, WINDOW)
}

/// Lets the drawings arrive that the page asks for.
pub(in crate::page) fn wait(rt: &mut Runtime<State>) {
    let start = Instant::now();
    while rt.state.diagrams.is_asking() {
        assert!(start.elapsed() < LONG, "a drawing does not come");
        std::thread::sleep(Duration::from_millis(1));
        rt.update(|s, tx| {
            poll(s, 0.0, tx);
        });
        settle(rt);
    }
}

/// The part that is selected, of the diagram that is this piece.
pub(in crate::page) fn part_of(rt: &Runtime<State>, piece: usize) -> Option<ChartPart> {
    let own = page(rt).own_part()?;
    assert_eq!(own.piece, piece);
    Some(own.part)
}

/// Where a part is on the screen, once its diagram has the caret.
pub(in crate::page) fn part_rect(rt: &Runtime<State>, piece: usize, part: ChartPart) -> [f32; 4] {
    let id = page(rt).ids[piece];
    let key = match part {
        Box(number) => format!("chart-{id}-box-{number}"),
        Arrow(number) => format!("chart-{id}-arrow-{number}"),
    };
    rect_of(rt, &key)
}

/// Puts the caret on the diagram that is this piece, and clicks a part of it.
pub(in crate::page) fn click_part(rt: &mut Runtime<State>, piece: usize, part: ChartPart) {
    go_onto(rt, piece);
    let (x, y) = centre(part_rect(rt, piece, part));
    click_at(rt, x, y);
}

fn go_onto(rt: &mut Runtime<State>, piece: usize) {
    rt.update(move |s: &mut State, _| {
        s.on_page(|page, doc| page.go_into(doc.text(), piece, true));
    });
    settle(rt);
    assert_eq!(place(rt), Where::On(piece));
}

/// The text that is selected.
fn selected(rt: &Runtime<State>) -> &str {
    let range = page(rt).ends().range();
    &text(rt)[range.start as usize..range.end as usize]
}

/// Checks that nothing was edited.
fn assert_same(rt: &Runtime<State>, before: &str, what: &str) {
    assert_eq!(text(rt), before, "{what}");
    assert_eq!(steps(rt, Way::Undo), 0, "{what}");
}

#[test]
fn a_click_selects() {
    let list = "flowchart TD\nA[One] & B[Two] --> C((Three))\nC -.->|again| C\nC <==> D\n";
    let nested = "flowchart LR\nsubgraph S\nA[/One/] --> B{{Two}}\nend\nA -- text --> C>Three]\n\
                  A --> C\nC ~~~ B";
    let of_lines = |start: &str, code: &str| {
        let code = code.lines().map(|line| format!("{start}{line}\n"));
        let code: String = code.collect();
        format!("{start}```mermaid\n{code}{start}```\n\nb\n")
    };
    let simple = "flowchart LR\nA[One] -->|yes| B{Two}\nB --> C";
    for (source, piece, size) in [
        (format!("a\n\n{}", of_lines("", simple)), 1, WINDOW),
        (format!("a\n\n{}", of_lines("", list)), 1, WINDOW),
        (format!("a\n\n{}", of_lines("", nested)), 1, WINDOW),
        (format!("> a\n>\n{}", of_lines("> ", simple)), 1, WINDOW),
        (format!("- a\n\n{}", of_lines("  ", simple)), 1, WINDOW),
        (format!("a\n\n{}", of_lines("", simple)), 1, (420.0, 700.0)),
    ] {
        for zoom in [-5, 0, 20] {
            let mut rt = drawn_in(&source, size);
            rt.update(move |s, _| s.font_steps = zoom);
            settle(&mut rt);
            wait(&mut rt);
            let code = code_of(&source, &page(&rt).split.pieces, piece);
            let picture = rt.state.diagrams.picture(&code).expect("a picture");
            let places = picture.places.clone().expect("places");
            let boxes = (0..)
                .zip(&places.boxes)
                .map(|(n, own)| (Box(n), own.is_some()));
            let arrows = (0..)
                .zip(&places.arrows)
                .map(|(n, own)| (Arrow(n), own.is_some()));
            let mut count = 0;
            for (part, _) in boxes.chain(arrows).filter(|(_, is_there)| *is_there) {
                go_onto(&mut rt, piece);
                let rect = part_rect(&rt, piece, part);
                let (x, y) = centre(rect);
                // At a large zoom and in the narrow window some are out of the page.
                if x > size.0 - 50.0 || y > size.1 {
                    continue;
                }
                click_at(&mut rt, x, y);
                assert_eq!(part_of(&rt, piece), Some(part), "zoom {zoom} in {source:?}");
                assert_focused(&rt, "a part");
                assert_eq!(part_rect(&rt, piece, part), rect, "nothing moves");
                count += 1;
            }
            assert!(count > 0, "zoom {zoom} in {source:?}");
            assert_same(&rt, &source, "after the clicks");
        }
    }
}

#[test]
fn a_click_selects_from_anywhere() {
    let mut rt = drawn(CHART);
    // The caret is in the paragraph above, and the click is on a text.
    let (x, y) = centre(text_rect(&rt, "Two"));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
    let (x, y) = centre(text_rect(&rt, "yes"));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Arrow(0)));
    // Several clicks are one.
    let (x, y) = centre(text_rect(&rt, "One"));
    for count in [2, 3] {
        clicks(&mut rt, (x, y), count);
        assert_eq!(part_of(&rt, 1), Some(Box(0)), "{count} clicks");
        assert_eq!(selected(&rt), "");
    }
    // It stays selected while the button is down.
    rt.pointer_down(x, y);
    settle(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    rt.pointer_up(x, y);
    settle(&mut rt);
    // Beside it is the diagram.
    let [left, top, ..] = part_rect(&rt, 1, Box(0));
    click_at(&mut rt, left - 3.0, top - 8.0);
    assert_eq!(place(&rt), Where::On(1));
    // And elsewhere is elsewhere.
    click_at(&mut rt, x, y);
    let (x, y) = centre(field_rect(&rt, 2));
    click_at(&mut rt, x, y);
    assert_eq!(place(&rt), Where::Piece(2));
    assert_same(&rt, CHART, "after all");
}

#[test]
fn a_part_of_a_wide_chart_that_is_scrolled() {
    // All side by side below the first one.
    let below: Vec<_> = (1..14)
        .map(|number| format!("N{number}[A long name]"))
        .collect();
    let code = format!("flowchart TD\nN0[Top] --> {}\n", below.join(" & "));
    let source = format!("a\n\n```mermaid\n{code}```\n\nb\n");
    let mut rt = drawn(&source);
    go_onto(&mut rt, 1);
    // It is wide. What scrolls cuts off all outside it, and the frame of a part at the edge is not.
    let scroll = rect_of(&rt, &format!("diagram-scroll-{}", page(&rt).ids[1]));
    let is_framed = |part: [f32; 4], from: usize| {
        let room = draw::FRAME_GAP + draw::FRAME_WIDTH;
        scroll[from] <= part[from] - room
            && part[from] + part[from + 2] + room <= scroll[from] + scroll[from + 2]
    };
    assert!(is_framed(part_rect(&rt, 1, Box(0)), 1), "above");
    let first = part_rect(&rt, 1, Box(1));
    assert!(is_framed(first, 0) && is_framed(first, 1), "{first:?}");
    let [_, top, _, height] = part_rect(&rt, 1, Box(0));
    let before = part_rect(&rt, 1, Box(6));
    rt.wheel_xy(500.0, top + height / 2.0, -400.0, 0.0);
    settle(&mut rt);
    let after = part_rect(&rt, 1, Box(6));
    assert!(
        (before[0] - after[0] - 400.0).abs() < 1.0,
        "{before:?} {after:?}"
    );
    let (x, y) = centre(after);
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Box(6)));
    assert_eq!(part_rect(&rt, 1, Box(6)), after, "it does not jump back");
}

/// A chart of 26 boxes below each other, `N0` to `N25`.
pub(super) fn tall_chart() -> String {
    let links = (0..25).map(|number| format!("N{number} --> N{}\n", number + 1));
    let links: String = links.collect();
    format!("a\n\n```mermaid\nflowchart TD\n{links}```\n\nb\n")
}

#[test]
fn a_part_of_a_chart_that_is_taller_than_the_window() {
    let source = tall_chart();
    for is_on_it in [false, true] {
        let mut rt = drawn(&source);
        if is_on_it {
            go_onto(&mut rt, 1);
        }
        rt.wheel_xy(400.0, 300.0, 0.0, -1000.0);
        settle(&mut rt);
        for (label, number) in [("N16", 16), ("N18", 18)] {
            let before = text_rect(&rt, label);
            assert!(before[1] > 100.0 && before[1] < 600.0, "{before:?}");
            let (x, y) = centre(before);
            click_at(&mut rt, x, y);
            assert_eq!(part_of(&rt, 1), Some(Box(number)));
            assert_eq!(text_rect(&rt, label), before, "a click on {label}");
            press(&mut rt, Key::Escape);
            assert_eq!(text_rect(&rt, label), before, "Escape from {label}");
            click_at(&mut rt, x, y);
            click_at(&mut rt, x + 200.0, y);
            assert_eq!(place(&rt), Where::On(1));
            assert_eq!(text_rect(&rt, label), before, "a click beside {label}");
        }
        assert_same(&rt, &source, "after the clicks");
    }
}

#[test]
fn what_a_part_does_not_take_scrolls_nothing() {
    let source = tall_chart();
    let ways: [(&str, Select); 5] = [
        ("a letter", |rt| letter(rt, "q")),
        ("text being composed", |rt| {
            rt.ime(Ime::Preedit("か".to_owned(), None, Vec::new()));
        }),
        ("composed text", |rt| {
            rt.ime(Ime::Commit("家".to_owned()));
        }),
        ("Ctrl+V", |rt| {
            rt.key(primary('v'));
        }),
        ("Ctrl+C", |rt| {
            rt.key(primary('c'));
        }),
    ];
    for (part, ways) in [(Box(16), &ways[3..]), (Arrow(16), &ways[..])] {
        for (name, act) in ways {
            let mut rt = drawn(&source);
            let board = rune::clipboard::memory();
            rt.use_clipboard(&board);
            board.set_text("held");
            go_onto(&mut rt, 1);
            rt.wheel_xy(400.0, 300.0, 0.0, -1000.0);
            settle(&mut rt);
            let before = part_rect(&rt, 1, part);
            let (x, y) = centre(before);
            click_at(&mut rt, x, y);
            act(&mut rt);
            settle(&mut rt);
            assert_eq!(part_of(&rt, 1), Some(part), "{name}");
            assert_eq!(part_rect(&rt, 1, part), before, "{name} on {part:?}");
            assert_same(&rt, &source, name);
        }
    }
}

#[test]
fn a_chart_that_cannot_be_edited_has_no_parts() {
    let open = "flowchart LR\nA[One] --> B[Two]\nC[\"open";
    for (code, label) in [(open, "Two"), ("pie\n\"Dogs\" : 3\n\"Cats\" : 1", "Dogs")] {
        let source = format!("a\n\n```mermaid\n{code}\n```\n\nb\n");
        let mut rt = drawn(&source);
        let (x, y) = centre(text_rect(&rt, label));
        click_at(&mut rt, x, y);
        assert_eq!(place(&rt), Where::On(1), "{code}");
        assert_same(&rt, &source, code);
    }
}

#[test]
fn escape_goes_out() {
    let mut rt = drawn(CHART);
    for part in [Box(2), Arrow(1)] {
        click_part(&mut rt, 1, part);
        press(&mut rt, Key::Escape);
        assert_eq!(place(&rt), Where::On(1), "{part:?}");
        assert_focused(&rt, "the frame");
    }
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::Piece(2));
}

#[test]
fn ctrl_a_twice() {
    for has_menu in [false, true] {
        let mut rt = drawn(CHART);
        rt.use_clipboard(&rune::clipboard::memory());
        click_part(&mut rt, 1, Box(0));
        let select_all = |rt: &mut Runtime<State>| {
            if has_menu {
                open_menu(rt);
                rt.resolve_popup(Some("select-all")).expect("an item");
            } else {
                rt.key(primary('a'));
            }
            settle(rt);
        };
        select_all(&mut rt);
        assert_eq!(place(&rt), Where::On(1));
        assert_eq!(selected(&rt), "");
        select_all(&mut rt);
        assert_eq!(selected(&rt), text(&rt).trim_end());
    }
}

/// A way to select.
type Select = fn(&mut Runtime<State>);

#[test]
fn a_selection_ends_the_part() {
    let block = "```mermaid\nflowchart LR\nA[One] -->|yes| B{Two}\nB --> C\n```";
    let ways: [(Select, String); 4] = [
        (|rt| press_with(rt, Key::Down, shift()), block.to_owned()),
        (|rt| press_with(rt, Key::Up, shift()), block.to_owned()),
        (
            |rt| {
                let from = centre(part_rect(rt, 1, Box(0)));
                let [left, top, ..] = field_rect(rt, 2);
                drag(rt, from, (left + 100.0, top + 5.0));
            },
            format!("{block}\n\nb"),
        ),
        (
            |rt| {
                rt.key(primary('a'));
                settle(rt);
                rt.key(primary('a'));
                settle(rt);
            },
            format!("a\n\n{block}\n\nb"),
        ),
    ];
    for (number, (select, expected)) in ways.into_iter().enumerate() {
        let mut rt = drawn(CHART);
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        click_part(&mut rt, 1, Box(0));
        select(&mut rt);
        assert_eq!(selected(&rt), expected, "way {number}");
        assert_eq!(part_of(&rt, 1), None);
        board.set_text("x");
        rt.key(primary('v'));
        settle(&mut rt);
        assert_eq!(text(&rt), CHART.replace(&expected, "x"), "way {number}");
    }
}

#[test]
fn shift_and_a_click_take_the_whole_chart() {
    let block = CHART
        .trim_start_matches("a\n\n")
        .trim_end_matches("\n\nb\n");
    for (piece, expected) in [(0, format!("a\n\n{block}")), (2, format!("{block}\n\nb"))] {
        let mut rt = drawn(CHART);
        click_part(&mut rt, 1, Box(1));
        let [left, top, width, _] = field_rect(&rt, piece);
        let x = if piece == 0 { left } else { left + width - 1.0 };
        rt.physical_input(PhysicalInput::Modifiers(shift()));
        click_at(&mut rt, x, top + 5.0);
        assert_eq!(selected(&rt), expected);
        assert_same(&rt, CHART, "after it");
    }
}

#[test]
fn a_small_drag_is_a_click() {
    let mut rt = drawn(CHART);
    let (x, y) = centre(text_rect(&rt, "One"));
    drag(&mut rt, (x, y), (x + 60.0, y + 5.0));
    assert_eq!(part_of(&rt, 1), Some(Box(0)), "what the press began on");
    assert_same(&rt, CHART, "after it");
}

#[test]
fn selecting_changes_nothing() {
    let mut rt = drawn(CHART);
    let height = |rt: &Runtime<State>| [field_rect(rt, 0), field_rect(rt, 2)];
    let before = height(&rt);
    for part in [Box(0), Arrow(0), Box(1), Arrow(1), Box(2)] {
        click_part(&mut rt, 1, part);
        assert_eq!(part_of(&rt, 1), Some(part));
        assert_eq!(height(&rt), before, "{part:?}");
        assert_same(&rt, CHART, "a part");
    }
}

#[test]
fn the_mode_ends_it() {
    let mut rt = drawn(CHART);
    click_part(&mut rt, 1, Box(1));
    rt.update(|s, tx| show_mode(s, tx, Mode::Source));
    settle(&mut rt);
    // The caret is at the text of the box.
    let doc = rt.state.doc.as_ref().expect("a document");
    let at = CHART.find("Two").expect("the text");
    assert_eq!(doc.edit.range(), (at, at));
    rt.update(|s, tx| show_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    assert_eq!(place(&rt), Where::On(1));
    assert_same(&rt, CHART, "after the modes");
}

/// Opens the menu from the keyboard.
fn open_menu(rt: &mut Runtime<State>) {
    press(rt, Key::ContextMenu);
    assert!(rt.popup_menu().is_some());
}

/// The items of the open menu that can be picked.
fn usable(rt: &Runtime<State>) -> Vec<String> {
    let entries = rt.popup_menu().expect("a menu").entries().iter();
    let usable = entries.filter_map(|entry| match entry {
        PopupEntry::Item(item) if item.is_enabled() => Some(item.id().to_owned()),
        _ => None,
    });
    usable.collect()
}

#[test]
fn what_a_part_does_not_take_yet() {
    for part in [Box(0), Arrow(0)] {
        let mut rt = drawn(CHART);
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        board.set_text("held");
        click_part(&mut rt, 1, part);
        let check = |rt: &Runtime<State>, what: &str| {
            assert_same(rt, CHART, what);
            assert_eq!(part_of(rt, 1), Some(part), "{what}");
            assert_focused(rt, what);
            assert_eq!(board.text().expect("a text").as_str(), "held", "{what}");
        };
        let is_arrow = matches!(part, Arrow(_));
        for key in [
            Key::Tab,
            Key::Left,
            Key::Right,
            Key::Up,
            Key::Down,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
        ] {
            press(&mut rt, key.clone());
            check(&rt, &format!("{key:?}"));
        }
        for key in [Key::Enter, Key::Tab] {
            press_with(&mut rt, key.clone(), shift());
            check(&rt, &format!("Shift and {key:?}"));
        }
        for key in ['x', 'c', 'v', 'b', 'i', 'k', 'z', 'y'] {
            rt.key(primary(key));
            settle(&mut rt);
            check(&rt, &format!("Ctrl and {key}"));
        }
        for key in [Key::Home, Key::End, Key::Left, Key::Up] {
            let mods = Mods {
                ctrl: true,
                ..Mods::default()
            };
            press_with(&mut rt, key.clone(), mods);
            check(&rt, &format!("Ctrl and {key:?}"));
        }
        if is_arrow {
            press(&mut rt, Key::Enter);
            check(&rt, "Enter");
            letter(&mut rt, "q");
            check(&rt, "a letter");
        }
        for ime in [
            Ime::Enabled,
            Ime::Preedit("か".to_owned(), None, Vec::new()),
            Ime::Commit("家".to_owned()),
            Ime::Preedit("か".to_owned(), None, Vec::new()),
            Ime::Disabled,
        ]
        .into_iter()
        .filter(|_| is_arrow)
        {
            rt.ime(ime.clone());
            settle(&mut rt);
            check(&rt, &format!("{ime:?}"));
        }
        open_menu(&mut rt);
        let expected = ["select-all", "show-in-source", "delete-diagram"];
        assert_eq!(usable(&rt), expected);
        rt.resolve_popup(None).expect("a menu");
        settle(&mut rt);
        check(&rt, "the menu");
        let rest = [
            Command::Language,
            Command::InsertTable,
            Command::Table(TableEdit::RowBelow),
            Command::DeleteTable,
        ];
        let commands = Command::TEXT.into_iter().chain(Command::TYPES);
        let commands = commands.chain(Command::AROUND).chain(Command::NUMBERING);
        for command in commands.chain(rest) {
            assert!(!can_apply(&rt, command), "{command:?}");
            run(&mut rt, command);
            check(&rt, &format!("{command:?}"));
        }
        assert_eq!(page(&rt).type_of_block(CHART), None);
    }
}

#[test]
fn the_menu_of_a_part() {
    let mut rt = drawn(CHART);
    rt.use_clipboard(&rune::clipboard::memory());
    let (x, y) = centre(text_rect(&rt, "Two"));
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.016);
    rt.secondary_up(x, y);
    settle(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(Box(1)), "a right click selects it");
    rt.resolve_popup(Some("delete-diagram")).expect("an item");
    settle(&mut rt);
    assert_eq!(text(&rt), "a\n\n\n\nb\n");
    rt.key(primary('z'));
    settle(&mut rt);
    assert_eq!((text(&rt), place(&rt)), (CHART, Where::On(1)));
    wait(&mut rt);
    click_part(&mut rt, 1, Box(2));
    open_menu(&mut rt);
    rt.resolve_popup(Some("show-in-source")).expect("an item");
    settle(&mut rt);
    let doc = rt.state.doc.as_ref().expect("a document");
    let at = CHART.find("C\n").expect("the box");
    assert_eq!((rt.state.mode, doc.edit.range()), (Mode::Source, (at, at)));
}

#[test]
fn the_rest_of_a_double_click_on_the_menu_leaves_the_caret() {
    let source = format!("{CHART}{}", "\nword\n".repeat(20));
    let mut rt = drawn(&source);
    rt.double_click_interval = 5.0;
    rt.use_clipboard(&rune::clipboard::memory());
    click_part(&mut rt, 1, Box(1));
    open_menu(&mut rt);
    rt.resolve_popup(Some("show-in-source")).expect("an item");
    settle(&mut rt);
    click_at(&mut rt, 400.0, 400.0);
    let doc = rt.state.doc.as_ref().expect("a document");
    let at = CHART.find("Two").expect("the text");
    assert_eq!((rt.state.mode, doc.edit.range()), (Mode::Source, (at, at)));
}

#[test]
fn a_task_elsewhere_leaves_it_selected() {
    let source = CHART.replace("\nb\n", "\n- [ ] b\n");
    let mut rt = drawn(&source);
    click_part(&mut rt, 1, Box(1));
    let id = page(&rt).ids[2];
    click(&mut rt, &format!("box-{id}"));
    assert_eq!(text(&rt), source.replace("[ ]", "[x]"));
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
}

#[test]
fn the_menu_deletes_no_other_diagram_after_the_file_changed() {
    let other = "```mermaid\nflowchart LR\nC[Three]\n```\n";
    let mut rt = drawn(CHART);
    rt.use_clipboard(&rune::clipboard::memory());
    click_part(&mut rt, 1, Box(1));
    open_menu(&mut rt);
    // The caret keeps its place in the bytes, where another diagram is now.
    let changed = format!("a\n\n{}{other}\n{CHART}", "\n".repeat(10));
    let loaded = Loaded {
        text: changed.clone(),
        has_bom: false,
        items: Vec::new(),
    };
    rt.update(move |s: &mut State, _| s.reload_shown(loaded));
    assert_eq!(place(&rt), Where::On(1));
    rt.resolve_popup(Some("delete-diagram")).expect("an item");
    settle(&mut rt);
    assert_eq!(text(&rt), changed);
}
