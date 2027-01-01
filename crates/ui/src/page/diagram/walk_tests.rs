//! Going from part to part with the keys.

use nagira_markdown::flowchart::ChartPart::{Arrow, Box};
use rune::{Key, Mods};

use super::super::keys::tests::{press, press_with, shift};
use super::super::on_block::tests::{letter, place, repeat};
use super::super::tests::{assert_focused, page, rect_of, text};
use super::tests::{click_part, drawn, go_onto, part_of, part_rect, tall_chart, wait};
use super::*;
use crate::document::undo::Way;
use crate::tests::acts::steps;
use crate::tests::helpers::settle;

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\n{code}\n```\n\nb\n")
}

const CROSS: &str = "flowchart TD\nU --> L & M & R\nM --> D\nU ~~~ D\nU ~~~|x| D";

#[test]
fn tab_goes_through_all_parts() {
    for (code, count, arrows) in [
        // The line that draws nothing is left out, unless it has a text.
        (CROSS, 5, vec![0, 1, 2, 3, 5]),
        ("flowchart LR\nA\nB", 2, vec![]),
    ] {
        let source = document(code);
        let mut rt = drawn(&source);
        go_onto(&mut rt, 1);
        press(&mut rt, Key::Enter);
        let parts: Vec<_> = (0..count)
            .map(Box)
            .chain(arrows.into_iter().map(Arrow))
            .collect();
        for part in &parts {
            assert_eq!(part_of(&rt, 1), Some(*part), "{code}");
            assert_focused(&rt, code);
            press(&mut rt, Key::Tab);
        }
        assert_eq!(place(&rt), Where::On(1), "past the last one");
        assert_focused(&rt, "the frame");
        click_part(&mut rt, 1, *parts.last().expect("a part"));
        for part in parts.iter().rev() {
            assert_eq!(part_of(&rt, 1), Some(*part), "back in {code}");
            press_with(&mut rt, Key::Tab, shift());
        }
        assert_eq!(place(&rt), Where::On(1), "before the first one");
        assert_eq!(text(&rt), source);
        assert_eq!(steps(&rt, Way::Undo), 0);
    }
}

#[test]
fn the_arrow_keys_go_from_box_to_box() {
    // U is above, D below, and L, M and R are side by side. Their numbers are 0, 4, 1, 2 and 3.
    let source = document("flowchart TD\nU --> L & M & R\nM --> D");
    let mut rt = drawn(&source);
    click_part(&mut rt, 1, Box(0));
    for (key, part) in [
        (Key::Up, Box(0)),
        (Key::Down, Box(2)),
        (Key::Left, Box(1)),
        (Key::Left, Box(1)),
        (Key::Right, Box(2)),
        (Key::Right, Box(3)),
        (Key::Left, Box(2)),
        (Key::Down, Box(4)),
        (Key::Up, Box(2)),
    ] {
        press(&mut rt, key.clone());
        assert_eq!(part_of(&rt, 1), Some(part), "{key:?}");
        assert_focused(&rt, "a box");
    }
    // From the line between M and D.
    for (key, part) in [(Key::Up, Box(2)), (Key::Down, Box(4))] {
        click_part(&mut rt, 1, Arrow(3));
        press(&mut rt, key);
        assert_eq!(part_of(&rt, 1), Some(part));
    }
    assert_eq!(text(&rt), source);
}

#[test]
fn a_box_straight_below_is_on_no_other_side() {
    // The middles of L and L2 are 0.1 points apart, and so are those of R and R2.
    let code =
        "flowchart TD\nS --> L[abc] & R[abcdefg]\nL --> L2[q] --> E[end]\nR --> R2[wwwww] --> E";
    let mut rt = drawn(&document(code));
    for (from, key, part) in [
        (Box(1), Key::Left, Box(1)),
        (Box(2), Key::Right, Box(2)),
        (Box(1), Key::Down, Box(3)),
        (Box(1), Key::Right, Box(2)),
    ] {
        click_part(&mut rt, 1, from);
        press(&mut rt, key.clone());
        assert_eq!(part_of(&rt, 1), Some(part), "{key:?} from {from:?}");
        press(&mut rt, Key::Escape);
    }
}

#[test]
fn tab_ends_an_open_text() {
    let mut rt = drawn(&document("flowchart LR\nA --> B"));
    click_part(&mut rt, 1, Box(0));
    for sign in ["x", " "] {
        letter(&mut rt, sign);
    }
    // The drawing has not come yet.
    press(&mut rt, Key::Tab);
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
    assert!(!page(&rt).is_text_open());
    letter(&mut rt, "y");
    press(&mut rt, Key::Tab);
    assert_eq!(part_of(&rt, 1), Some(Arrow(0)));
    letter(&mut rt, "z");
    assert_eq!(text(&rt), document("flowchart LR\nA[Ax] -->|z| B[By]"));
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(steps(&rt, Way::Undo), 3, "one for each text");
}

#[test]
fn enter_goes_into_a_flowchart_only() {
    for code in [
        "pie\n\"Dogs\" : 3\n\"Cats\" : 1",
        "flowchart LR",
        "flowchart LR\nA[One] --> B[Two]\nC[\"open",
    ] {
        let source = document(code);
        let mut rt = drawn(&source);
        go_onto(&mut rt, 1);
        press(&mut rt, Key::Enter);
        assert_eq!(place(&rt), Where::On(1), "{code}");
        assert_eq!(text(&rt), source);
    }
    // One that is held does not go on into the text.
    let mut rt = drawn(&document(CROSS));
    go_onto(&mut rt, 1);
    repeat(&mut rt, Key::Enter);
    assert_eq!(place(&rt), Where::On(1));
    press(&mut rt, Key::Enter);
    repeat(&mut rt, Key::Enter);
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(!page(&rt).is_text_open());
}

#[test]
fn the_other_keys_go_on_from_the_diagram() {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let none = Mods::default();
    for (key, mods) in [
        (Key::Home, none),
        (Key::End, none),
        (Key::PageUp, none),
        (Key::PageDown, none),
        (Key::Home, ctrl),
        (Key::End, ctrl),
    ] {
        let source = document(CROSS);
        let mut rt = drawn(&source);
        go_onto(&mut rt, 1);
        press_with(&mut rt, key.clone(), mods);
        let expected = place(&rt);
        for part in [Box(2), Arrow(1)] {
            click_part(&mut rt, 1, part);
            press_with(&mut rt, key.clone(), mods);
            assert_eq!(place(&rt), expected, "{key:?} {mods:?}");
        }
        assert_eq!(text(&rt), source);
    }
}

#[test]
fn a_part_out_of_view_is_scrolled_to() {
    let is_in_view = |rt: &rune::Runtime<State>, part| {
        let [left, top, width, height] = part_rect(rt, 1, part);
        let [own_left, own_top, own_width, own_height] = rect_of(rt, "doc");
        assert!(
            left >= own_left - 1.0
                && top >= own_top - 1.0
                && left + width <= own_left + own_width + 1.0
                && top + height <= own_top + own_height + 1.0,
            "{part:?} at {left} {top}"
        );
    };
    let names: Vec<_> = (0..40).map(|n| format!("N{n}[A long name]")).collect();
    let wide = document(&format!("flowchart LR\n{}", names.join(" --> ")));
    for source in [tall_chart(), wide] {
        let mut rt = drawn(&source);
        go_onto(&mut rt, 1);
        press(&mut rt, Key::Enter);
        is_in_view(&rt, Box(0));
        for number in 1..20 {
            press(&mut rt, Key::Tab);
            assert_eq!(part_of(&rt, 1), Some(Box(number)));
            is_in_view(&rt, Box(number));
        }
        letter(&mut rt, "x");
        press(&mut rt, Key::Tab);
        wait(&mut rt);
        is_in_view(&rt, Box(20));
        for _ in 0..12 {
            press_with(&mut rt, Key::Tab, shift());
        }
        is_in_view(&rt, Box(8));
    }
}

#[test]
fn a_part_whose_diagram_is_far_out_of_view_is_scrolled_to() {
    let below = "Some text.\n\n".repeat(400);
    for (source, from, key, part) in [
        (document("flowchart LR\nA --> B"), None, Key::Enter, Box(0)),
        (
            document("flowchart LR\nA --> B"),
            Some(Box(0)),
            Key::Tab,
            Box(1),
        ),
        (
            document("flowchart LR\nA --> B"),
            Some(Box(0)),
            Key::Right,
            Box(1),
        ),
        (tall_chart(), None, Key::Enter, Box(0)),
        (tall_chart(), Some(Box(1)), Key::Tab, Box(2)),
    ] {
        let mut rt = drawn(&format!("{source}{below}"));
        go_onto(&mut rt, 1);
        if let Some(from) = from {
            click_part(&mut rt, 1, from);
        }
        rt.update(|_, tx| tx.scroll_to_y("doc", 6_000.0));
        settle(&mut rt);
        let y = rt.state.scroll_y;
        assert!(y > 5_000.0, "{y} before {key:?} to {part:?}");
        press(&mut rt, key.clone());
        wait(&mut rt);
        assert_eq!(part_of(&rt, 1), Some(part), "{key:?}");
        let [_, top, _, height] = part_rect(&rt, 1, part);
        let [_, own_top, _, own_height] = rect_of(&rt, "doc");
        assert!(
            top >= own_top - 1.0 && top + height <= own_top + own_height + 1.0,
            "{key:?} goes to {part:?} at {top}"
        );
    }
}

#[test]
fn a_part_in_the_middle_of_a_tall_chart_far_out_of_view_is_scrolled_to() {
    let beside = "Some text.\n\n".repeat(400);
    let mut rt = drawn(&format!("{beside}{}{beside}", tall_chart()));
    let id = page(&rt).ids[401];
    for (from, key, part) in [
        (Box(12), Key::Tab, Box(13)),
        (Box(12), Key::Up, Box(11)),
        (Arrow(12), Key::Tab, Arrow(13)),
    ] {
        for y in [0.0, 1e6] {
            rt.update(|s: &mut State, tx| {
                let row = s.page_row_key(id);
                s.on_page(|page, doc| page.select_part(doc.text(), id, from));
                tx.scroll_into_view(row);
            });
            settle(&mut rt);
            wait(&mut rt);
            rt.update(|_, tx| tx.scroll_to_y("doc", y));
            settle(&mut rt);
            press(&mut rt, key.clone());
            wait(&mut rt);
            assert_eq!(part_of(&rt, 401), Some(part), "{key:?}");
            let [_, top, _, height] = part_rect(&rt, 401, part);
            let [_, own_top, _, own_height] = rect_of(&rt, "doc");
            assert!(
                top >= own_top - 1.0 && top + height <= own_top + own_height + 1.0,
                "{key:?} goes to {part:?} at {top} from {y}"
            );
        }
    }
}

#[test]
fn a_diagram_far_out_of_view_is_scrolled_to_when_its_part_is_left() {
    let below = "Some text.\n\n".repeat(400);
    for (from, key, mods) in [
        (Box(0), Key::Tab, shift()),
        (Arrow(0), Key::Tab, Mods::default()),
        (Box(1), Key::Escape, Mods::default()),
    ] {
        let mut rt = drawn(&format!("{}{below}", document("flowchart LR\nA --> B")));
        click_part(&mut rt, 1, from);
        rt.update(|_, tx| tx.scroll_to_y("doc", 6_000.0));
        settle(&mut rt);
        press_with(&mut rt, key.clone(), mods);
        assert_eq!(place(&rt), Where::On(1));
        let y = rt.state.scroll_y;
        assert!(y < 500.0, "{key:?} from {from:?} stays at {y}");
    }
    // It does not move while the diagram is seen in part.
    let mut rt = drawn(&tall_chart());
    click_part(&mut rt, 1, Box(0));
    rt.update(|_, tx| tx.scroll_to_y("doc", 300.0));
    settle(&mut rt);
    let y = rt.state.scroll_y;
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(rt.state.scroll_y, y);
}

#[test]
fn tab_goes_on_from_an_arrow_that_is_not_seen_any_more() {
    for (mods, next) in [(Mods::default(), Arrow(2)), (shift(), Arrow(0))] {
        let mut rt = drawn(&document("flowchart LR\nA --> B\nA ~~~|x| B\nB --> C"));
        click_part(&mut rt, 1, Arrow(1));
        press(&mut rt, Key::Enter);
        press(&mut rt, Key::Backspace);
        wait(&mut rt);
        assert_eq!(
            text(&rt),
            document("flowchart LR\nA --> B\nA ~~~ B\nB --> C")
        );
        assert_eq!(part_of(&rt, 1), Some(Arrow(1)));
        press_with(&mut rt, Key::Tab, mods);
        assert_eq!(part_of(&rt, 1), Some(next));
    }
}

#[test]
fn all_of_the_text_of_an_arrow_is_scrolled_to() {
    let label = "a long text of an arrow that wraps to some lines";
    let names: Vec<_> = (0..13).map(|n| format!("N{n}[A long name]")).collect();
    let link = format!(" -->|{label}| ");
    for direction in ["LR", "TD"] {
        let code = format!("flowchart {direction}\n{}", names.join(&link));
        let mut rt = drawn(&document(&code));
        click_part(&mut rt, 1, Box(0));
        let mut check = |key: Key, mods, part| {
            press_with(&mut rt, key, mods);
            assert_eq!(part_of(&rt, 1), Some(part));
            let field = page(&rt).active_key();
            let [left, top, width, height] = rect_of(&rt, &field);
            let [own_left, own_top, own_width, own_height] = rect_of(&rt, "doc");
            assert!(
                left >= own_left - 2.0
                    && top >= own_top - 2.0
                    && left + width <= own_left + own_width + 2.0
                    && top + height <= own_top + own_height + 2.0,
                "{part:?} in {direction} at {left} {top}, {width} wide"
            );
        };
        for number in 1..13 {
            check(Key::Tab, Mods::default(), Box(number));
        }
        for number in 0..12 {
            check(Key::Tab, Mods::default(), Arrow(number));
        }
        for number in (0..11).rev() {
            check(Key::Tab, shift(), Arrow(number));
        }
    }
}
