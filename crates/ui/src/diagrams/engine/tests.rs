use std::fmt::Write;
use std::thread;

use nagira_render::{Item, Role};
use rune::shape::Op;
use rune::{Cx, El, Env, Runtime};

use super::super::picture::{Label, read};
use super::*;

mod backslash;

const LIGHT: Look = Look {
    dark: false,
    narrow: false,
};

/// Each type with some of its labels.
const TYPES: &[(&str, &[&str])] = &[
    ("flowchart LR\nA[One] --> B{Two}", &["One", "Two"]),
    (
        "sequenceDiagram\nAnn->>Bob: Hello",
        &["Ann", "Bob", "Hello"],
    ),
    (
        "stateDiagram-v2\n[*] --> Still\nStill --> Moving",
        &["Still", "Moving"],
    ),
    (
        "classDiagram\nAnimal <|-- Duck\nAnimal : +int age",
        &["Animal", "Duck", "+int age"],
    ),
    (
        "erDiagram\nCUSTOMER ||--o{ ORDER : places",
        &["CUSTOMER", "ORDER", "places"],
    ),
    (
        "gantt\ntitle Plan\ndateFormat YYYY-MM-DD\nsection One\nDesign :a1, 2026-01-01, 10d",
        &["Plan", "One", "Design"],
    ),
    (
        "pie title Pets\n\"Dogs\" : 60\n\"Cats\" : 40",
        &["Pets", "Dogs", "Cats", "60%"],
    ),
    ("mindmap\n  root((Root))\n    Leaf", &["Root", "Leaf"]),
    (
        "timeline\ntitle History\n2004 : Start",
        &["History", "2004", "Start"],
    ),
    (
        "journey\ntitle Day\nsection Work\nMake tea: 5: Me",
        &["Day", "Work", "Make tea", "Me"],
    ),
    (
        "gitGraph\ncommit id: \"first\"\nbranch dev\ncommit id: \"second\"",
        &["main", "dev", "first", "second"],
    ),
    (
        "quadrantChart\ntitle Reach\nx-axis Low --> High\ny-axis Few --> Many\nItem: [0.3, 0.6]",
        &["Reach", "Low", "Many", "Item"],
    ),
    (
        "xychart-beta\ntitle Sales\nx-axis [jan, feb]\ny-axis 0 --> 10\nbar [3, 7]",
        &["Sales", "jan", "feb"],
    ),
    ("sankey-beta\nSun,Heat,10", &["Sun 10", "Heat 10"]),
    (
        "block-beta\ncolumns 2\na[\"One\"] b[\"Two\"]",
        &["One", "Two"],
    ),
    (
        "requirementDiagram\nrequirement need {\nid: 1\ntext: works\n}",
        &["need", "ID: 1", "Text: works"],
    ),
    (
        "C4Context\nPerson(a, \"Customer\")\nSystem(b, \"Bank\")\nRel(a, b, \"Uses\")",
        &["Customer", "Bank", "Uses"],
    ),
];

/// Runs `work` on a thread of its own, as the app does.
fn on_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    thread::spawn(work).join().expect("the thread ends well")
}

fn try_draw(source: &str, look: Look) -> Result<Picture, Failure> {
    let source = source.to_owned();
    on_a_thread(move || draw(&source, look))
}

fn drawn(source: &str, look: Look) -> Picture {
    try_draw(source, look).unwrap_or_else(|err| panic!("{err:?} for {source}"))
}

fn try_read(svg: &str) -> Result<Picture, Failure> {
    let svg = svg.to_owned();
    on_a_thread(move || read(&svg))
}

fn texts(picture: &Picture) -> Vec<&str> {
    let labels = picture.labels.iter();
    labels.map(|label| label.text.as_str()).collect()
}

fn label<'a>(picture: &'a Picture, text: &str) -> &'a Label {
    let mut labels = picture.labels.iter();
    labels
        .find(|label| label.text == text)
        .unwrap_or_else(|| panic!("no label {text} in {:?}", texts(picture)))
}

/// An SVG as the engine writes it, with `inner` as its drawing.
fn svg(inner: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\" viewBox=\"0 0 40 20\">\n  \
         <g>\n{inner}  </g>\n</svg>\n"
    )
}

const TEXT: &str =
    "    <text x=\"1\" y=\"9\" fill=\"#102030\" font-family=\"serif\" font-size=\"13\">a</text>\n";

#[test]
fn every_type_is_drawn() {
    for (source, labels) in TYPES {
        let picture = drawn(source, LIGHT);
        let [width, height] = picture.size;
        assert!(width > 0.0 && height > 0.0, "{source}");
        for text in *labels {
            label(&picture, text);
        }
    }
}

/// Each branch is a dashed line as wide as the drawing.
#[test]
fn a_git_graph_with_many_branches_is_drawn() {
    let branches = (0..60).fold("gitGraph\ncommit\n".to_owned(), |mut all, i| {
        let _ = write!(all, "branch b{i}\ncommit\ncheckout main\nmerge b{i}\n");
        all
    });
    let picture = drawn(&branches, LIGHT);
    assert!(picture.bytes < MAX_SVG / 20, "{}", picture.bytes);
}

#[test]
fn what_cannot_be_drawn_says_why() {
    let chain = (0..401).fold("flowchart TD\n".to_owned(), |mut all, i| {
        let _ = writeln!(all, "n{i} --> n{}", i + 1);
        all
    });
    let nested = (0..9).fold("flowchart TD\n".to_owned(), |mut all, i| {
        let _ = writeln!(all, "subgraph s{i}");
        all
    });
    let nested = format!("{nested}A --> B\n{}", "end\n".repeat(9));
    let mut huge = format!("{}\n", "%".repeat(99)).repeat(MAX_BYTES / 100 + 1);
    huge.truncate(MAX_BYTES + 1);
    let long = format!("flowchart TD\nA[{}]", "a".repeat(MAX_LINE + 1));
    let of_type = |name: &str| Failure::Type(name.to_owned());
    let cases = [
        ("kanban\n  Todo", of_type("kanban")),
        ("flowchrat LR\nA-->B", of_type("flowchrat")),
        ("flowchart TD\n???", Failure::Line(2)),
        ("", Failure::NoCode),
        ("%% nothing", Failure::NoCode),
        ("---\ntitle: x\n---", Failure::NoCode),
        ("flowchart TD", Failure::NoBoxes),
        ("flowchart TD\n%% x\nclassDef a fill:red", Failure::NoBoxes),
        ("flowchart TD\nsubgraph s\nend", Failure::NoBoxes),
        ("flowchart TD\nclassDef a fill:red\n???", Failure::Line(3)),
        (&chain, Failure::TooLarge),
        (&nested, Failure::TooLarge),
        (&huge, Failure::TooLarge),
        (&long, Failure::TooLarge),
    ];
    for (source, expected) in cases {
        let start: String = source.chars().take(60).collect();
        assert_eq!(
            try_draw(source, LIGHT).map(|_| ()),
            Err(expected),
            "{start}"
        );
    }
}

#[test]
fn the_limits_themselves_are_allowed() {
    let line = "%".repeat(MAX_LINE);
    assert_eq!(check(&line), Ok(()));
    assert_eq!(check(&format!("{line}\r{line}\r\n{line}\n")), Ok(()));
    assert_eq!(check(&format!("{line}%")), Err(Failure::TooLarge));
    assert_eq!(check(&"%\n".repeat(MAX_BYTES / 2)), Ok(()));
}

/// `count` lines after a header.
fn lines(header: &str, count: usize, line: impl Fn(usize) -> String) -> String {
    let lines = (0..count).map(line);
    [header.to_owned()]
        .into_iter()
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_diagram_can_have_400_items() {
    // Most of them have long dashed lines. A block diagram is a block itself. With two boxes, a link is three items.
    type Code = fn(usize) -> String;
    let types: [(Code, usize); 9] = [
        (
            |count| lines("sequenceDiagram", count, |_| "a-->>b: c".to_owned()),
            400,
        ),
        (
            |count| lines("block-beta\ncolumns 10", count, |i| format!("b{i}")),
            399,
        ),
        (
            |count| {
                let need = |i| format!("requirement r{i} {{\nid: {i}\n}}");
                lines("requirementDiagram", count, need)
            },
            400,
        ),
        (
            |count| lines("classDiagram", count, |i| format!("class C{i}")),
            400,
        ),
        (|count| lines("erDiagram", count, |i| format!("E{i}")), 400),
        (
            |count| lines("pie", count, |i| format!("\"part {i}\" : 1")),
            400,
        ),
        (
            |count| lines("flowchart TD", count, |i| format!("a{i} -.-> b{i}")),
            133,
        ),
        (
            |count| lines("classDiagram", count, |i| format!("A{i} ..> B{i}")),
            133,
        ),
        (
            |count| lines("erDiagram", count, |i| format!("A{i} ||..o{{ B{i} : x")),
            133,
        ),
    ];
    for (of, most) in types {
        drawn(&of(most), LIGHT);
        let over = try_draw(&of(most + 1), LIGHT).map(|_| ());
        assert_eq!(over, Err(Failure::TooLarge), "{}", of(1));
    }
}

/// The engine gives the dashes of its elements a limit for the whole drawing, and an arrow past it would have no line.
#[test]
fn a_flowchart_of_many_dashed_arrows_has_places() {
    let near = |i: usize| (1..4).map(move |more| format!("n{i} -.-> n{}", i + more));
    let links: Vec<_> = (0..100).flat_map(near).take(294).collect();
    let tall = format!("flowchart TD\n{}", links.join("\n"));
    let wide = |i| format!("n{i} -.->|a text of this arrow| n{}", i + 1);
    for code in [tall, lines("flowchart TD", 199, wide)] {
        let places = drawn(&code, LIGHT).places.expect("places");
        let mut arrows = places.arrows.iter();
        assert!(arrows.all(|arrow| !arrow.line.is_empty()));
    }
}

#[test]
fn a_long_type_is_cut() {
    assert_eq!(
        try_draw(&"é".repeat(100), LIGHT).map(|_| ()),
        Err(Failure::Type("é".repeat(40)))
    );
}

#[test]
fn a_type_is_fit_to_be_shown() {
    for (header, shown) in [
        ("a\u{7}b\nc", "a\u{fffd}b\u{fffd}c"),
        (
            "\u{202e}a\u{2069}\u{61c}\u{200f}",
            "\u{fffd}a\u{fffd}\u{fffd}\u{fffd}",
        ),
        ("a\u{2028}b", "a\u{fffd}b"),
        (
            "\u{feff}a\u{ad}\u{200b}\u{2060}",
            "\u{fffd}a\u{fffd}\u{fffd}\u{fffd}",
        ),
        ("\u{5db}\u{200c}\u{5df}", "\u{5db}\u{200c}\u{5df}"),
    ] {
        assert_eq!(type_name(header), shown);
    }
}

#[test]
fn a_diagram_that_starts_with_a_semicolon_has_no_type() {
    for source in [";", ";graph LR\nA-->B"] {
        assert_eq!(
            try_draw(source, LIGHT).map(|_| ()),
            Err(Failure::Other),
            "{source}"
        );
    }
}

#[test]
fn line_endings_do_not_matter() {
    let expected = drawn("graph LR\nA-->B", LIGHT);
    for source in ["graph LR\r\nA-->B", "graph LR\rA-->B"] {
        let picture = drawn(source, LIGHT);
        assert_eq!(picture.size, expected.size, "{source:?}");
        assert_eq!(texts(&picture), texts(&expected), "{source:?}");
    }
}

#[test]
fn escapes_are_read() {
    let picture = drawn("graph LR\nA[\"a < b & 'c'\"]", LIGHT);
    assert_eq!(texts(&picture), ["a < b & 'c'"]);
    let text = TEXT.replace(">a<", ">&amp;lt; &quot;&gt;<");
    let picture = try_read(&svg(&text)).expect("a picture");
    assert_eq!(texts(&picture), ["&lt; \">"]);
}

#[test]
fn a_narrow_page_turns_a_wide_flowchart() {
    let source =
        "flowchart LR\nA[First step] --> B[Second step] --> C[Third step] --> D[Fourth step]";
    let narrow = Look {
        narrow: true,
        ..LIGHT
    };
    let [width, height] = drawn(source, LIGHT).size;
    assert!(width > height, "{width} by {height}");
    let [width, height] = drawn(source, narrow).size;
    assert!(width < height, "{width} by {height}");
}

#[test]
fn the_theme_changes_the_colors_only() {
    let source = "graph LR\nA-->B";
    let dark = Look {
        dark: true,
        ..LIGHT
    };
    let (light, dark) = (drawn(source, LIGHT), drawn(source, dark));
    assert_eq!(light.size, dark.size);
    assert_eq!(texts(&light), texts(&dark));
    assert_ne!(label(&light, "A").color, label(&dark, "A").color);
}

#[test]
fn italic_text_stays_italic() {
    let picture = drawn("classDiagram\nclass Shape\n<<interface>> Shape", LIGHT);
    let mut labels = picture.labels.iter();
    let interface = labels.find(|label| label.text.contains("interface"));
    assert!(interface.expect("the label").font.italic);
    assert!(!label(&picture, "Shape").font.italic);
}

#[test]
fn code_in_a_label_is_monospaced() {
    let picture = drawn("graph LR\nA[\"call `run` now\"]", LIGHT);
    let code = &label(&picture, "call run now").code;
    assert_eq!(code.len(), 1);
    assert_eq!(code[0].0, 5..8);
}

#[test]
fn each_line_of_a_label_stands_in_the_middle() {
    let source = "graph LR\nA[a label that is so long that the engine puts it on several lines]";
    let picture = drawn(source, LIGHT);
    assert!(picture.labels.len() > 1);
    let middle = picture.size[0] / 2.0;
    for label in &picture.labels {
        assert_eq!(label.text, label.text.trim());
        let at = label.at[0] + label.width / 2.0;
        assert!((at - middle).abs() < 0.1, "{at} and {middle}");
    }
}

#[test]
fn a_drawing_with_too_many_lines_is_refused() {
    let full = svg(&TEXT.repeat(MAX_LABELS));
    let picture = try_read(&full).expect("a picture");
    assert_eq!(picture.labels.len(), MAX_LABELS);
    assert_eq!(picture.bytes, full.len());
    let over = try_read(&svg(&TEXT.repeat(MAX_LABELS + 1)));
    assert_eq!(over.map(|_| ()), Err(Failure::TooLarge));
}

#[test]
fn what_the_reader_does_not_know_is_refused() {
    let path = "    <path d=\"M1 2L3 4L5 6Z\" fill=\"#102030\"/>\n";
    let known = svg(&format!("{path}{TEXT}"));
    assert!(try_read(&known).is_ok());
    let unknown = [
        svg("    <circle r=\"1\"/>\n"),
        known.replacen(" width=\"40\"", "", 1),
        known.replace("L3 4", "LNaN 4"),
        known.replace("L3 4", "C3 4"),
        known.replace("<path", "<path stroke-dasharray=\"1\""),
        known.replace("#102030", "#123"),
        known.replace("<g>", "<g transform=\"scale(2)\">"),
        known[..known.len() / 2].to_owned(),
        known.trim_end().trim_end_matches("</svg>").to_owned(),
        format!("{known}<g>"),
        String::new(),
    ];
    for svg in unknown {
        let read = try_read(&svg).map(|_| ());
        assert_eq!(read, Err(Failure::Other), "{svg}");
    }
}

/// The forms of a path that the engine writes, and what they are drawn as.
#[test]
fn a_path_is_read_as_it_is_written() {
    let ops = |path: &str| try_read(&svg(path)).map(|picture| picture.shape.ops.clone());
    let of = |op: &Op| match op {
        Op::Fill { points, .. } => (points.clone(), None),
        Op::Stroke {
            points,
            closed,
            width,
            ..
        } => (points.clone(), Some((*closed, *width, Vec::new()))),
        Op::StrokeStyled(op) => {
            let dashes = op.style.dash_array().to_vec();
            (op.points.clone(), Some((op.closed, op.width, dashes)))
        }
        op => panic!("{op:?}"),
    };
    let sides =
        "<path d=\"M1 2H5V4.5H1Z\" fill=\"#102030\" stroke=\"#405060\" stroke-width=\"2\"/>\n";
    let read: Vec<_> = ops(sides)
        .expect("an area and its line")
        .iter()
        .map(of)
        .collect();
    let corners = vec![[1.0, 2.0], [5.0, 2.0], [5.0, 4.5], [1.0, 4.5]];
    assert_eq!(
        read,
        [
            (corners.clone(), None),
            (corners, Some((true, 2.0, vec![])))
        ]
    );

    let dashed = "<path d=\"M1 2L30 2\" fill=\"none\" stroke=\"#405060\" stroke-width=\"1.5\" stroke-linecap=\"butt\" stroke-dasharray=\"4 3\"/>\n";
    let read: Vec<_> = ops(dashed).expect("a dashed line").iter().map(of).collect();
    assert_eq!(
        read,
        [(
            vec![[1.0, 2.0], [30.0, 2.0]],
            Some((false, 1.5, vec![4.0, 3.0]))
        )]
    );

    for unknown in [
        dashed.replace("4 3", "4"),
        dashed.replace("4 3", "4 3 2"),
        dashed.replace("4 3", "0 0"),
        dashed.replace("4 3", "-4 3"),
        dashed.replace("fill=\"none\"", ""),
        // An open line without its ends.
        dashed.replace(" stroke-linecap=\"butt\"", ""),
        sides.replace("H5", "H5 6"),
        sides.replace("M1 2H5", "H5"),
        sides.replace("H5", "h5"),
        sides.replace("H5", "M5 2"),
    ] {
        assert!(ops(&unknown).is_err(), "{unknown}");
    }
}

/// The corners of a round box go from side to side, and bulge to the outside.
#[test]
fn a_round_corner_is_a_quarter_of_a_circle() {
    let round = "<path d=\"M4 0H16A4 4 0 0 1 20 4V6A4 4 0 0 1 16 10H4A4 4 0 0 1 0 6V4A4 4 0 0 1 4 0Z\" fill=\"#102030\"/>\n";
    let picture = try_read(&svg(round)).expect("a round box");
    let [Op::Fill { points, .. }] = &*picture.shape.ops else {
        panic!("one area");
    };
    assert_eq!(points.len(), 1 + 4 + 4 * 6);
    for &[x, y] in points {
        let middle = [x.clamp(4.0, 16.0), y.clamp(4.0, 6.0)];
        let away = (x - middle[0]).hypot(y - middle[1]);
        assert!((away - 4.0).abs() < 0.001, "{x} {y}");
    }
    for unknown in [
        round.replace("A4 4 0 0 1 20 4", "A4 4 0 1 1 20 4"),
        round.replace("A4 4 0 0 1 20 4", "A4 4 0 0 0 20 4"),
        round.replace("A4 4 0 0 1 20 4", "A4 4 0 0 1 20 9"),
        round.replace("A4 4 0 0 1 20 4", "A4 4 0 0 1 20"),
    ] {
        assert!(try_read(&svg(&unknown)).is_err(), "{unknown}");
    }
}

/// Rune makes a picture as large as the window of each area of points that is too long.
#[test]
fn a_long_box_is_drawn_as_a_rectangle() {
    let ops = |path: &str| {
        let path = format!("<path d=\"{path}\" fill=\"#102030\"/>\n");
        let picture = try_read(&svg(&path)).expect("an area");
        picture.shape.ops.clone()
    };
    let round = |end: f32| {
        let side = end - 4.0;
        format!(
            "M16 0A4 4 0 0 1 20 4V{side}A4 4 0 0 1 16 {end}H4A4 4 0 0 1 0 {side}V4A4 4 0 0 1 4 0Z"
        )
    };
    let [Op::Rect { rect, radius, .. }] = &*ops(&round(9000.0)) else {
        panic!("a round rectangle");
    };
    assert_eq!((*rect, *radius), ([0.0, 0.0, 20.0, 9000.0], 4.0));
    let [Op::Rect { rect, radius, .. }] = &*ops("M1 2H9001V12H1Z") else {
        panic!("a rectangle");
    };
    assert_eq!((*rect, *radius), ([1.0, 2.0, 9000.0, 10.0], 0.0));
    let slanted = "M1 2L9001 2L8001 12L1 12Z";
    // It starts at its right end.
    let wave: Vec<_> = (0..30)
        .map(|n| format!("L{} {}", 8000 - n * 200, n % 2))
        .collect();
    let wave = format!("M9000 9{}Z", wave.concat());
    for other in [&*round(900.0), "M1 2H901V12H1Z", slanted, &*wave] {
        assert!(matches!(&*ops(other), [Op::Fill { .. }]), "{other}");
    }
}

#[test]
fn a_drawing_grows_with_its_scale_at_once() {
    fn view(state: &(Picture, f32), _: &mut Cx<(Picture, f32)>) -> El {
        state.0.el(state.1, &(0..0), false)
    }
    /// How far apart the labels are, and the scale of the shapes.
    fn measures(rt: &Runtime<(Picture, f32)>) -> [f32; 2] {
        let elements = rt.elements();
        let left = |text: &str| {
            let mut all = elements.iter();
            let label = all.find(|e| e.text.as_deref() == Some(text));
            label.expect("a label").rect[0]
        };
        let shapes = elements.iter().find(|e| e.role == "image");
        [left("Two") - left("One"), shapes.expect("the shapes").scale]
    }
    let picture = drawn("flowchart LR\nA[One] --> B[Two]", LIGHT);
    let env = Env {
        system_dark: false,
        scale: 2.0,
    };
    let mut rt = Runtime::new((picture, 1.0), view, (900.0, 700.0), env);
    rt.frame(0.0);
    let [apart, scale] = measures(&rt);
    assert_eq!(scale, 1.0);
    rt.update(|state, _| state.1 = 3.0);
    rt.frame(0.0);
    let [larger, scale] = measures(&rt);
    assert_eq!(scale, 3.0);
    assert!((larger - apart * 3.0).abs() < 1.0, "{larger} and {apart}");
}

#[test]
fn a_picture_can_leave_its_thread() {
    fn can_leave<T: Send + Sync>() {}
    can_leave::<Picture>();
}

/// The document that the diagrams are tried and measured with.
const DOCUMENT: &str = include_str!("../../../../../tests/fixtures/markdown/diagrams.md");

#[test]
fn every_diagram_of_the_fixture_is_drawn() {
    let items = nagira_render::items(&nagira_markdown::parse(DOCUMENT));
    let codes: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            Item::Row(row) if row.role == Role::Diagram => Some(row.text.as_str()),
            _ => None,
        })
        .collect();
    let kind = |code: &str| code.split_whitespace().next().map(str::to_owned);
    // Each type once, in the order of `TYPES` or any other, and the large flowchart.
    let mut found: Vec<_> = codes.iter().map(|code| kind(code)).collect();
    let mut expected: Vec<_> = TYPES.iter().map(|(code, _)| kind(code)).collect();
    expected.push(kind("flowchart"));
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
    for code in codes {
        // The engine gets it as it is.
        assert_eq!(super::backslash::hide(code), None);
        drawn(code, LIGHT);
    }
}
