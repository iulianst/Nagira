//! The selected part stays in its place on the screen, in each frame.

use std::time::{Duration, Instant};

use nagira_markdown::flowchart::ChartPart::{Arrow, Box};
use rune::{Key, KeyEvent, Mods, Runtime, WheelEvent};

use super::super::keys::tests::press;
use super::super::tests::{page, text};
use super::back_tests::reload;
use super::draw::part_key;
use super::tests::{drawn_in, go_onto, part_of, wait};
use super::*;
use crate::changes::poll;
use crate::document::undo::Way;
use crate::tests::helpers::{primary, settle};

const WINDOW: (f32, f32) = (900.0, 700.0);

/// The most that a part may move, in points.
const MOST: f32 = 1.0;

/// How long a test waits for a drawing.
const LONG: Duration = Duration::from_secs(20);

/// How many frames are looked at once all is drawn.
const FRAMES: usize = 4;

/// The diagram is this piece, in the middle of the document.
const DIAGRAM: usize = 20;

/// Is typed in a box, and wraps in it.
const TYPED: &str = "a longer text with many words";

const CHARTS: [&str; 6] = [
    "flowchart TD\nA[One] --> B{Two}\nB -->|yes| C\nB -->|no| D[Four]\nC --> E\nD --> E",
    "flowchart LR\nA[One] --> B[Two]\nB --> C[Three]\nA --> D[A longer text]\nD --> C",
    "flowchart BT\nA((One)) --> B\nA --> C & D\nC --> E[/Five/]",
    "flowchart TD\nsubgraph s\nA --> B[Two]\nend\nB --> C\nC --> A",
    "flowchart RL\nA[One<br>two] -->|a text| B\nB -.-> C([Three])",
    "flowchart TD\nN[Top] --> A1[A long name] & A2[A long name] & A3[A long name] & A4[A long name] & \
     A5[A long name] & A6[A long name] & A7[A long name] & A8[A long name] & A9[A long name]",
];

fn document(code: &str) -> String {
    let around = "A paragraph.\n\n".repeat(DIAGRAM);
    format!("{around}```mermaid\n{code}\n```\n\n{around}")
}

/// The page with the diagram, which is drawn.
fn shown(code: &str) -> Runtime<State> {
    let mut rt = drawn_in(&document(code), WINDOW);
    rt.poll = Some(poll);
    // The first time, it is not drawn yet, and so not as high.
    for _ in 0..2 {
        centre_diagram(&mut rt);
        wait(&mut rt);
    }
    rt
}

fn centre_diagram(rt: &mut Runtime<State>) {
    let row = rt.state.page_row_key(page(rt).ids[DIAGRAM]);
    rt.update(move |_, tx| tx.scroll_center(row));
    settle(rt);
}

/// Selects this part of the diagram, which is in the middle of the window.
fn select(rt: &mut Runtime<State>, part: ChartPart) {
    centre_diagram(rt);
    go_onto(rt, DIAGRAM);
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select_part(doc.text(), page.ids[DIAGRAM], part));
    });
    settle(rt);
    assert_eq!(part_of(rt, DIAGRAM), Some(part));
}

fn selected(code: &str, part: ChartPart) -> Runtime<State> {
    let mut rt = shown(code);
    select(&mut rt, part);
    rt
}

/// Where the selected part is, if its drawing is that of now.
fn own_place(rt: &Runtime<State>) -> Option<[f32; 4]> {
    let own = page(rt).own_part()?;
    let key = part_key(page(rt).ids[own.piece], own.part);
    let elements = rt.elements();
    let own = elements.iter().find(|e| e.key.as_deref() == Some(&*key));
    own.map(|own| own.rect)
}

/// Looks at each frame until all is drawn and for a while after, and gives where the selected part was in them.
fn frames(rt: &mut Runtime<State>) -> Vec<[f32; 4]> {
    let start = Instant::now();
    let mut seen = Vec::new();
    let mut left = FRAMES;
    while left > 0 {
        assert!(start.elapsed() < LONG, "a drawing does not come");
        rt.frame(1.0 / 120.0);
        seen.extend(own_place(rt));
        if rt.state.diagrams.is_asking() {
            left = FRAMES;
            std::thread::sleep(Duration::from_millis(1));
        } else {
            left -= 1;
        }
    }
    assert!(!seen.is_empty(), "it is drawn");
    seen
}

/// Checks each frame, and gives how far the part is off in width at the end.
fn assert_held(rt: &mut Runtime<State>, was: [f32; 4], what: &str) -> f32 {
    let seen = frames(rt);
    let last = seen[seen.len() - 1];
    for place in seen {
        assert!(
            (place[1] - was[1]).abs() < MOST,
            "{what}: {was:?}, {place:?}"
        );
        assert!(
            (place[0] - last[0]).abs() < MOST,
            "{what}: it comes in one go"
        );
    }
    (last[0] - was[0]).abs()
}

/// Presses a key, and leaves the frames to the test.
fn send(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
}

fn boxes_of(code: &str) -> u32 {
    read(code, &LIMITS).expect("a chart").boxes().len() as u32
}

#[test]
fn the_box_stays() {
    type_in_boxes(&CHARTS[..3]);
}

#[test]
fn the_box_stays_in_other_charts() {
    type_in_boxes(&CHARTS[3..]);
}

/// Types in the first boxes of each chart, and looks at every frame.
fn type_in_boxes(charts: &[&str]) {
    let mut off = Vec::new();
    for code in charts {
        let mut rt = shown(code);
        for number in 0..boxes_of(code).min(5) {
            select(&mut rt, Box(number));
            for sign in TYPED.chars() {
                let was = own_place(&rt).expect("a drawn box");
                send(&mut rt, Key::Text(sign.to_string()));
                let what = format!("{sign:?} in {number} of {code}");
                off.push(assert_held(&mut rt, was, &what));
            }
        }
    }
    off.sort_by(f32::total_cmp);
    assert!(off[off.len() / 2] < MOST, "half of them stay in width too");
}

#[test]
fn at_the_start_of_the_document_the_box_moves() {
    let code = "flowchart TD\nA --> B --> C";
    let mut rt = drawn_in(&format!("```mermaid\n{code}\n```\n\nText.\n"), WINDOW);
    rt.poll = Some(poll);
    let id = page(&rt).ids[0];
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select_part(doc.text(), id, Box(0)));
    });
    settle(&mut rt);
    let was = places(&rt)[1].1;
    send(&mut rt, Key::Delete);
    let seen = frames(&mut rt);
    assert!(rt.state.scroll_y.abs() < f32::EPSILON);
    let now = seen[seen.len() - 1];
    assert!(now[1] < was[1] - 20.0, "{was:?}, {now:?}");
}

/// Where the parts of the drawing are, by their keys.
fn places(rt: &Runtime<State>) -> Vec<(String, [f32; 4])> {
    let elements = rt.elements();
    let own = elements.iter().filter_map(|e| {
        let key = e.key.as_ref().filter(|key| key.starts_with("chart-"))?;
        Some((key.clone(), e.rect))
    });
    own.collect()
}

#[test]
fn the_nearest_box_stays_after_a_delete_and_its_undo() {
    for code in CHARTS {
        let mut rt = shown(code);
        for number in 0..boxes_of(code).min(3) {
            select(&mut rt, Box(number));
            let what = format!("without {number} of {code}");
            let before = places(&rt);
            send(&mut rt, Key::Delete);
            let seen = frames(&mut rt);
            let next = own_name(&rt);
            let was = place_of(&before, &rt, code, &next);
            let [left, _, width, _] = was;
            // One that was out of view is scrolled to.
            let is_in_view = 0.0 <= left && left + width <= WINDOW.0;
            for now in seen.iter().filter(|_| is_in_view) {
                assert!((now[1] - was[1]).abs() < MOST, "{what}: {was:?}, {now:?}");
            }
            // The box that comes back was not drawn. The one that was selected stays.
            let was = seen[seen.len() - 1];
            rt.update(|s, tx| crate::undo::go(s, tx, Way::Undo));
            frames(&mut rt);
            assert_ne!(own_name(&rt), next, "{what}");
            let now = place_of(&places(&rt), &rt, code, &next);
            assert!((now[1] - was[1]).abs() < MOST, "{what}: {was:?}, {now:?}");
        }
    }
}

/// The name of the box that is selected.
fn own_name(rt: &Runtime<State>) -> String {
    let code = code_of(text(rt), &page(rt).split.pieces, DIAGRAM);
    let Some(Box(own)) = part_of(rt, DIAGRAM) else {
        panic!("a box is selected");
    };
    let chart = read(&code, &LIMITS).expect("a chart");
    chart.boxes()[own as usize].name.clone()
}

/// Where the box `name` of the chart with the code `code` is among `places`.
fn place_of(
    places: &[(String, [f32; 4])],
    rt: &Runtime<State>,
    code: &str,
    name: &str,
) -> [f32; 4] {
    let chart = read(code, &LIMITS).expect("a chart");
    let number = chart.boxes().iter().position(|own| own.name == name);
    let number = number.expect("a box of it") as u32;
    let key = part_key(page(rt).ids[DIAGRAM], Box(number));
    let own = places.iter().find(|(own, _)| *own == key);
    own.expect("it is drawn").1
}

#[test]
fn undo_and_redo_hold_it_with_a_drawing_that_is_there() {
    // A longer first line makes all boxes below come lower.
    let mut rt = selected(CHARTS[4], Box(0));
    let was = own_place(&rt).expect("a drawn box");
    for sign in ["a", "b", "\u{65e5}"] {
        send(&mut rt, Key::Text(sign.to_owned()));
        assert_held(&mut rt, was, sign);
    }
    for way in [Way::Undo, Way::Redo, Way::Undo] {
        let was = own_place(&rt).expect("a drawn box");
        rt.update(move |s, tx| crate::undo::go(s, tx, way));
        assert_held(&mut rt, was, &format!("{way:?}"));
    }
}

#[test]
fn a_box_of_a_diagram_that_is_taller_than_the_window_stays() {
    let chain: Vec<_> = (0..16).map(|number| format!("N{number}[A]")).collect();
    let code = format!("flowchart TD\n{}", chain.join(" --> "));
    let mut rt = shown(&code);
    for number in [8, 3, 12] {
        select(&mut rt, Box(number));
        let id = page(&rt).ids[DIAGRAM];
        rt.update(move |_, tx| tx.scroll_center(part_key(id, Box(number))));
        settle(&mut rt);
        let [_, top, ..] = place_of(&places(&rt), &rt, &code, "N0");
        assert!(top < 0.0 || number == 3, "its start is out of view");
        let before = places(&rt);
        send(&mut rt, Key::Delete);
        let seen = frames(&mut rt);
        let was = place_of(&before, &rt, &code, &own_name(&rt));
        for now in seen {
            assert!((now[1] - was[1]).abs() < MOST, "{number}: {was:?}, {now:?}");
        }
        rt.update(|s, tx| crate::undo::go(s, tx, Way::Undo));
        frames(&mut rt);
    }
}

#[test]
fn the_text_of_an_arrow_stays() {
    for (code, number) in [
        (CHARTS[0], 1),
        (CHARTS[0], 0),
        (CHARTS[1], 3),
        (CHARTS[4], 0),
    ] {
        let mut rt = selected(code, Arrow(number));
        // A text that is new is in the middle of the line, and grows from there.
        send(&mut rt, Key::Text("x".to_owned()));
        frames(&mut rt);
        for sign in "more words".chars() {
            let was = own_place(&rt).expect("a drawn text");
            send(&mut rt, Key::Text(sign.to_string()));
            assert_held(&mut rt, was, &format!("{sign} in {number} of {code}"));
        }
    }
}

#[test]
fn the_shift_goes_back() {
    let mut rt = selected("flowchart LR\nA[One] --> B", Box(0));
    let first = own_place(&rt).expect("a drawn box");
    press(&mut rt, Key::Enter);
    for _ in 0..3 {
        send(&mut rt, Key::Backspace);
        frames(&mut rt);
    }
    rt.update(|s, _| {
        let owner = s.diagram_owner();
        s.diagrams.set_shift(owner, 40.0);
        s.diagrams.revision += 1;
    });
    settle(&mut rt);
    let moved = own_place(&rt).expect("a drawn box");
    assert!((moved[0] - first[0] - 40.0).abs() < MOST);
    // It stays with another part, and on the diagram.
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Escape);
    let left = |rt: &Runtime<State>| places(rt)[0].1[0];
    assert!((left(&rt) - moved[0]).abs() < MOST);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Up);
    assert!((left(&rt) - first[0]).abs() < MOST);
}

#[test]
fn a_change_on_disk_holds_nothing() {
    let mut rt = selected(CHARTS[0], Box(2));
    let source = text(&rt).replace("A[One]", "A[One<br>more<br>lines]");
    let shift = |rt: &Runtime<State>| rt.state.diagrams.shift(rt.state.diagram_owner());
    let owner = rt.state.diagram_owner();
    rt.state.diagrams.set_shift(owner, 40.0);
    assert!(shift(&rt) > 0.0);
    reload(&mut rt, source);
    assert_eq!(part_of(&rt, DIAGRAM), Some(Box(2)));
    assert!(shift(&rt) <= 0.0);
}

#[test]
fn the_box_stays_in_width_after_the_window_got_narrower() {
    let code = "flowchart LR\nA[One] --> B\nC[Three] --> B";
    let mut rt = selected(code, Box(1));
    rt.update(|s, _| {
        let owner = s.diagram_owner();
        s.diagrams.set_shift(owner, 400.0);
        s.diagrams.revision += 1;
    });
    // Now there is not so much room, and the drawing is moved by less.
    rt.set_viewport((790.0, 700.0), 2.0);
    settle(&mut rt);
    wait(&mut rt);
    let before = places(&rt);
    send(&mut rt, Key::Delete);
    frames(&mut rt);
    let was = place_of(&before, &rt, code, &own_name(&rt));
    let now = own_place(&rt).expect("a drawn box");
    assert!((now[0] - was[0]).abs() < MOST, "{was:?}, {now:?}");
}

/// The page with a box deleted in a diagram far from both ends. Its drawing comes once there is a poll.
fn without_a_box() -> (Runtime<State>, String) {
    const ABOVE: usize = 60;
    let lines = |from: usize| -> String {
        let all = (from..from + ABOVE).map(|number| format!("Line {number}.\n\n"));
        all.collect()
    };
    let (above, below) = (lines(0), lines(ABOVE));
    let code = CHARTS[0];
    let mut rt = drawn_in(
        &format!("{above}```mermaid\n{code}\n```\n\n{below}"),
        WINDOW,
    );
    let id = page(&rt).ids[ABOVE];
    let row = rt.state.page_row_key(id);
    for _ in 0..2 {
        let row = row.clone();
        rt.update(move |_, tx| tx.scroll_center(row));
        settle(&mut rt);
        wait(&mut rt);
    }
    go_onto(&mut rt, ABOVE);
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select_part(doc.text(), id, Box(0)));
    });
    settle(&mut rt);
    send(&mut rt, Key::Delete);
    settle(&mut rt);
    assert!(rt.state.diagrams.is_asking());
    (rt, row)
}

#[test]
fn a_diagram_out_of_view_moves_nothing() {
    for turn in [-600.0, 600.0] {
        let (mut rt, row) = without_a_box();
        rt.wheel_xy(450.0, 300.0, 0.0, turn);
        settle(&mut rt);
        let lines = |rt: &Runtime<State>| -> Vec<(String, f32)> {
            let elements = rt.elements();
            let own = elements.iter().filter_map(|e| {
                let text = e.text.as_ref().filter(|text| text.starts_with("Line "))?;
                Some((text.clone(), e.rect[1]))
            });
            own.collect()
        };
        let height = |rt: &Runtime<State>| {
            let elements = rt.elements();
            let own = elements.iter().find(|e| e.key.as_deref() == Some(&*row));
            own.expect("it is built").rect[3]
        };
        let (before, was) = (lines(&rt), height(&rt));
        rt.poll = Some(poll);
        wait(&mut rt);
        assert!(height(&rt) < was - 20.0, "the drawing came");
        let after = lines(&rt);
        let in_view = before.iter().filter(|(_, y)| (100.0..600.0).contains(y));
        let mut count = 0;
        for (text, y) in in_view {
            let now = after.iter().find(|(own, _)| own == text);
            let (_, now) = now.expect("it is still in view");
            assert!((now - y).abs() < MOST, "{turn}: {text} {y}, {now}");
            count += 1;
        }
        assert!(count > 10);
    }
}

#[test]
fn a_drawing_that_moves_nothing_leaves_the_wheel_alone() {
    let mut rt = selected(CHARTS[0], Box(2));
    rt.poll = None;
    send(&mut rt, Key::Text("x".to_owned()));
    settle(&mut rt);
    let start = rt.state.scroll_y;
    let mut turn = WheelEvent::new(0.0, 120.0).at(450.0, 300.0);
    turn.notch = true;
    rt.wheel_event(turn);
    rt.frame(1.0 / 120.0);
    while !rt.state.diagrams.take_arrived(0.0) {
        std::thread::sleep(Duration::from_millis(1));
    }
    rt.update(|s, tx| s.follow_part(true, tx));
    rt.frame(1.0 / 120.0);
    let way = start - rt.state.scroll_y;
    assert!(0.0 < way && way < 100.0, "it is still on its way: {way}");
}

#[test]
fn a_box_that_an_undo_brings_back_out_of_view_is_scrolled_to() {
    let chain: Vec<_> = (0..16).map(|number| format!("N{number}[A]")).collect();
    let mut rt = selected(&format!("flowchart TD\n{}", chain.join(" --> ")), Box(0));
    send(&mut rt, Key::Delete);
    frames(&mut rt);
    // The next box is at the top of the view, and the one that comes back is above it.
    let id = page(&rt).ids[DIAGRAM];
    rt.update(move |_, tx| tx.scroll_center(part_key(id, Box(0))));
    settle(&mut rt);
    rt.wheel_xy(450.0, 300.0, 0.0, -330.0);
    settle(&mut rt);
    let area = |rt: &Runtime<State>| {
        let elements = rt.elements();
        let own = elements.iter().find(|e| e.key.as_deref() == Some("doc"));
        own.expect("the page").rect
    };
    rt.key(primary('z'));
    frames(&mut rt);
    assert_eq!(own_name(&rt), "N0");
    let now = own_place(&rt).expect("a drawn box");
    assert!(area(&rt)[1] <= now[1], "{now:?}");
}
