use std::fmt::Write;
use std::thread;

use nagira_markdown::flowchart::{Chart, ChartPart, read};
use rune::{Cx, Env, Runtime};

use super::super::engine::{LIMITS, Look, draw, prepared};
use super::*;

const WIDE: Look = Look {
    dark: false,
    narrow: false,
};
const NARROW: Look = Look {
    dark: true,
    narrow: true,
};

/// Each kind of brackets.
const BRACKETS: [(&str, &str); 14] = [
    ("[", "]"),
    ("(", ")"),
    ("([", "])"),
    ("[[", "]]"),
    ("[(", ")]"),
    ("((", "))"),
    ("(((", ")))"),
    (">", "]"),
    ("{", "}"),
    ("{{", "}}"),
    ("[/", "/]"),
    ("[\\", "\\]"),
    ("[/", "\\]"),
    ("[\\", "/]"),
];

/// Each shape of `@{ }`.
const SHAPES: &str = "rect event pill subproc db circ dbl-circ odd question prepare in-out out-in priority manual \
                      start junction stop summary bang cloud card collate com-link comment brace-r braces delay das \
                      disk display div-proc document lin-doc docs tag-doc extract manual-file join internal-storage \
                      shaded-process loop-limit manual-input processes paper-tape stored-data tag-rect text";

/// Lines with each head, and lists, repeats and loops.
const ARROWS: &str = "
    a --> b
    a --> b
    a -->|two<br>lines| b
    b --- c
    b -.->|dotted| c
    c -.- d
    c ==>|thick| d
    d === e
    d --o|round| e
    e --x f
    e <-->|both| f
    f o--o g
    f x--x|crossed| g
    g x-.-x h
    h ~~~|unseen| i
    i ~~~ j
    j --> j
    j x-.-x|loop| j
    j ~~~|alone| j
    k & l --> m & n
    n --> k
    a ---->|long| n
    a --> sub
    sub -->|out| z
    subgraph sub [A title]
        s1 --> s2
        s2 -->|in| s1
        subgraph
            t1 --> s1
        end
        s1 --> sub
    end";

fn all_shapes() -> String {
    let mut code = "---\ntitle: Each shape\n---\nflowchart TD\n".to_owned();
    for (number, (open, close)) in BRACKETS.iter().enumerate() {
        writeln!(code, "x{number}{open}Box {number}{close}").expect("a line");
    }
    for (number, name) in SHAPES.split_whitespace().enumerate() {
        writeln!(
            code,
            "y{number}@{{ shape: {name}, label: \"Step {number}\" }}"
        )
        .expect("a line");
        writeln!(code, "x{} --> y{number}", number % BRACKETS.len()).expect("a line");
    }
    code
}

fn chart(code: &str) -> Chart {
    read(code, &LIMITS).unwrap_or_else(|why| panic!("{why:?} for {code}"))
}

/// On a thread of its own, as the app does it.
fn drawn(code: &str, look: Look) -> Picture {
    let own = code.to_owned();
    let picture = thread::spawn(move || draw(&own, look));
    let picture = picture.join().expect("the thread ends well");
    picture.unwrap_or_else(|why| panic!("{why:?} for {code}"))
}

/// Whether `at` is in `rect`, or at most `room` beside it.
fn is_in(at: Point, [x, y, width, height]: [f32; 4], room: f32) -> bool {
    (x - room..=x + width + room).contains(&at[0])
        && (y - room..=y + height + room).contains(&at[1])
}

/// The sides of all shapes of `picture`.
fn ink_of(picture: &Picture) -> Vec<[Point; 2]> {
    let ops = picture.shape.ops.iter();
    ops.flat_map(|op| {
        let points = match op {
            Op::Fill { points, .. } | Op::Stroke { points, .. } => points.clone(),
            Op::StrokeStyled(op) => op.points.clone(),
            Op::Segment { a, b, .. } => vec![*a, *b],
            op => panic!("{op:?}"),
        };
        let next = points.iter().cycle().skip(1);
        let sides: Vec<_> = points.iter().zip(next).map(|(&a, &b)| [a, b]).collect();
        sides
    })
    .collect()
}

/// How far `at` is from the line between two points.
fn distance(at: Point, [a, b]: [Point; 2]) -> f32 {
    let (way, own) = ([b[0] - a[0], b[1] - a[1]], [at[0] - a[0], at[1] - a[1]]);
    let length = way[0].powi(2) + way[1].powi(2);
    let part = if length > 0.0 {
        ((own[0] * way[0] + own[1] * way[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (own[0] - part * way[0]).hypot(own[1] - part * way[1])
}

/// The lines of `text` in one.
fn words(picture: &Picture, text: Option<&TextPlace>) -> String {
    let Some(text) = text else {
        return String::new();
    };
    let lines = picture.labels[text.labels.clone()].iter();
    let lines: Vec<&str> = lines.map(|line| line.text.as_str()).collect();
    lines.join(" ")
}

/// Checks the place of each part of `code`.
fn check(code: &str, look: Look) {
    let chart = chart(code);
    let picture = drawn(code, look);
    let places = picture.places.as_ref().expect("places");
    let ink = ink_of(&picture);
    // A dashed line is one in the picture, and its dashes have points of their own in the places.
    let is_ink = |at: &Point| ink.iter().any(|&side| distance(*at, side) < 0.03);
    assert_eq!(places.boxes.len(), chart.boxes().len());
    for (number, (own, place)) in (0..).zip(chart.boxes().iter().zip(&places.boxes)) {
        let place = place
            .as_ref()
            .unwrap_or_else(|| panic!("no place for {own:?}"));
        assert_eq!(*place.name, *own.name);
        assert!(place.rect[2] > 5.0 && place.rect[3] > 5.0, "{place:?}");
        let corners = corners(place.rect);
        assert!(
            place.outline == corners || place.outline.iter().all(is_ink),
            "{place:?}"
        );
        assert!(place.outline.iter().all(|&at| is_in(at, place.rect, 0.5)));
        let is_shown = chart.takes_text(ChartPart::Box(number));
        let text = if is_shown { &*own.text } else { "" };
        assert_eq!(words(&picture, place.text.as_ref()), text, "{own:?}");
        let text = place.text.iter().flat_map(|text| super::corners(text.rect));
        assert!(
            text.into_iter().all(|at| is_in(at, place.rect, 0.0)),
            "{place:?}"
        );
    }
    assert_eq!(places.arrows.len(), chart.arrows().len());
    for (arrow, place) in chart.arrows().iter().zip(&places.arrows) {
        let is_seen = arrow.kind.line != Line::Unseen;
        assert_eq!(
            [Some(place.from.clone()), Some(place.to.clone())],
            [arrow.from, arrow.to].map(|end| end_name(&chart, end))
        );
        assert_eq!(place.line.is_empty(), !is_seen);
        assert!(place.line.iter().all(is_ink), "{place:?}");
        // The engine leaves out the text of an unseen arrow from a box to itself.
        let is_drawn = is_seen || arrow.from != arrow.to;
        let text = arrow
            .text
            .as_deref()
            .filter(|_| is_drawn)
            .unwrap_or_default();
        assert_eq!(
            words(&picture, place.text.as_ref()),
            text.replace('\n', " ")
        );
        let ends = [
            (arrow.from, place.line.first()),
            (arrow.to, place.line.last()),
        ];
        for (end, at) in ends {
            if let (End::Box(number), Some(&at)) = (end, at) {
                let own = places.boxes[number as usize].as_ref().expect("a box");
                assert!(is_in(at, own.rect, 12.0), "{at:?} of {arrow:?} at {own:?}");
            }
        }
    }
}

#[test]
fn all_shapes_have_a_place() {
    for look in [WIDE, NARROW] {
        check(&all_shapes(), look);
        for direction in ["TD", "BT", "LR", "RL"] {
            check(&format!("graph {direction}{ARROWS}"), look);
        }
    }
}

#[test]
fn parts_without_a_place() {
    let picture = drawn(
        "graph TD\nA@{ shape: text, label: \" \" } ~~~ B[\" \"]\nB --> C\nstyle C color:#00000000,fill:none,stroke:none",
        WIDE,
    );
    let places = picture.places.expect("places");
    let arrow = &places.arrows[0];
    assert!(places.boxes[0].is_none() && arrow.line.is_empty() && arrow.text.is_none());
    let [_, blank, unseen] = &places.boxes[..] else {
        panic!("{places:?}");
    };
    for own in [blank, unseen] {
        let own = own.as_ref().expect("a box");
        assert!(own.rect[2] > 5.0 && own.rect[3] > 5.0, "{own:?}");
        assert!(own.text.is_none(), "{own:?}");
    }
    // A chart that is not edited, and another type.
    for code in ["graph TD\nA[**a\nb**] --> B", "sequenceDiagram\nA->>B: Hi"] {
        assert!(drawn(code, WIDE).places.is_none(), "{code}");
    }
}

#[test]
fn a_part_that_is_not_seen_leaves_the_others_their_places() {
    // Braces have only lines, and the text is all that is left of the first box.
    let code = "graph TD\nA@{ shape: braces, label: One } --> B@{ shape: brace, label: \" \" }\nstyle A stroke-width:0\nstyle B stroke-width:0";
    let places = drawn(code, WIDE).places.expect("places");
    let [Some(own), None] = &places.boxes[..] else {
        panic!("{places:?}");
    };
    let text = own.text.as_ref().expect("a text");
    assert_eq!(own.rect, text.rect);
    assert!(places.arrows[0].line.len() > 1);
    // The engine draws a line that is 0 wide, but nothing is left of the other arrow.
    let code = "graph TD\nA --> B\nA ~~~|\"` ` ` `\"| B\nlinkStyle 0 stroke-width:0";
    let places = drawn(code, WIDE).places.expect("places");
    assert!(places.boxes.iter().all(Option::is_some));
    let has_place = |own: &ArrowPlace| !own.line.is_empty() || own.text.is_some();
    let arrows: Vec<_> = places.arrows.iter().map(has_place).collect();
    assert_eq!(arrows, [true, false], "{places:?}");
    // Only blanks are left of the first title without its marks for code.
    for title in ["` ` ` `", "Two"] {
        check(
            &format!("---\ntitle: {title}\n---\ngraph TD\nA[One] -->|x| B"),
            WIDE,
        );
    }
}

/// Gives `el`, or the one in it that has the key `from`, the key `to`.
fn rename(el: &mut El, from: &str, to: &str) -> bool {
    if el.key.as_deref() == Some(from) {
        let own = std::mem::replace(el, rune::el());
        *el = own.key(to.to_owned());
        return true;
    }
    el.children.iter_mut().any(|child| rename(child, from, to))
}

#[test]
fn a_change_of_the_tree_is_seen() {
    let code = "graph TD\nA[One] -->|x| B\nA --> B";
    let picture = drawn(code, WIDE);
    let chart = chart(code);
    let given = |from: &str, to: &str| {
        let mut tree = prepared(code, WIDE);
        assert!(rename(&mut tree, from, to), "{from}");
        places(&tree, &chart, &picture)
    };
    assert!(given("n:A", "n:A").is_some());
    for (from, to) in [
        ("n:A", "node:A"),
        ("n:A", "n:C"),
        ("n:A.t0", "n:A.t1"),
        ("e:A>B", "e:B>A"),
        ("e:A>B~1", "e:A>B~2"),
        ("e:A>B.t0", "e:A>B"),
    ] {
        assert!(given(from, to).is_none(), "{from} to {to}");
    }
    let mut tree = prepared(code, WIDE);
    tree.children.clear();
    assert!(places(&tree, &chart, &picture).is_none());
}

#[test]
fn a_text_that_is_left_out() {
    type State = (Picture, Range<usize>);
    fn view(state: &State, _: &mut Cx<State>) -> El {
        state.0.el(1.0, &state.1, false)
    }
    let picture = drawn("graph TD\nA[One] -->|two<br>lines| B[Three]", WIDE);
    let places = picture.places.as_ref().expect("places");
    let text = places.arrows[0].text.as_ref();
    let hidden = text.expect("a text").labels.clone();
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    for (hidden, left) in [(hidden, 2), (0..0, 4)] {
        let mut rt = Runtime::new((picture.clone(), hidden), view, (900.0, 700.0), env);
        rt.frame(0.0);
        let elements = rt.elements();
        let shown = elements.iter().filter_map(|own| own.text.clone());
        let mut shown: Vec<_> = shown.collect();
        shown.sort_unstable();
        let all = ["One", "Three", "lines", "two"];
        assert_eq!(shown, all[..left]);
    }
}

#[test]
fn places_count_as_memory() {
    let code = "graph TD\nA[One] --> B[Two]";
    let mut picture = drawn(code, WIDE);
    let places = picture.places.take().expect("places");
    let svg =
        rune_mermaid::render_svg_bare(code, &super::super::engine::style(WIDE)).expect("a drawing");
    assert_eq!(picture.bytes, svg.len() + places.bytes());
    let points = places
        .boxes
        .iter()
        .flatten()
        .map(|own| own.outline.len())
        .sum::<usize>();
    assert!(places.bytes() > points * size_of::<Point>());
}
