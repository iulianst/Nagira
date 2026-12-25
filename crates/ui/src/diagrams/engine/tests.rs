use std::fmt::Write;
use std::thread;

use rune::{Cx, El, Env, OpticalSize, Runtime};

use super::super::picture::{Label, read};
use super::*;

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
    let branches = (0..60).fold("gitGraph\ncommit\n".to_owned(), |mut all, i| {
        let _ = write!(all, "branch b{i}\ncommit\ncheckout main\nmerge b{i}\n");
        all
    });
    let of_type = |name: &str| Failure::Type(name.to_owned());
    let cases = [
        ("kanban\n  Todo", of_type("kanban")),
        ("flowchrat LR\nA-->B", of_type("flowchrat")),
        ("flowchart TD\n???", Failure::Line(2)),
        ("", Failure::Other),
        ("%% nothing", Failure::Other),
        ("flowchart TD", Failure::Other),
        (&chain, Failure::TooLarge),
        (&nested, Failure::TooLarge),
        (&huge, Failure::TooLarge),
        (&long, Failure::TooLarge),
        (&branches, Failure::TooLarge),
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
fn types_with_long_dashed_lines_can_have_fewer_items() {
    let sequence = |count| lines("sequenceDiagram", count, |_| "a-->>b: c".to_owned());
    let block = |count| lines("block-beta\ncolumns 10", count, |i| format!("b{i}"));
    let class = |count| lines("classDiagram", count, |i| format!("class C{i}"));
    let entity = |count| lines("erDiagram", count, |i| format!("E{i}"));
    let need = |i| format!("requirement r{i} {{\nid: {i}\n}}");
    let requirement = |count| lines("requirementDiagram", count, need);
    // A block diagram is a block itself.
    for (of, most) in [
        (&sequence as &dyn Fn(usize) -> String, 100),
        (&block, 99),
        (&class, 100),
        (&entity, 100),
        (&requirement, 100),
    ] {
        drawn(&of(most), LIGHT);
        let over = try_draw(&of(most + 1), LIGHT).map(|_| ());
        assert_eq!(over, Err(Failure::TooLarge), "{}", of(1));
    }
    let pie = |count| lines("pie", count, |i| format!("\"part {i}\" : 1"));
    drawn(&pie(101), LIGHT);
    drawn(&pie(400), LIGHT);
    let over = try_draw(&pie(401), LIGHT).map(|_| ());
    assert_eq!(over, Err(Failure::TooLarge));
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
fn letters_keep_their_proportions() {
    let picture = drawn("graph LR\nA[One]", LIGHT);
    let one = label(&picture, "One");
    assert_eq!(one.font.size, 13.0);
    let font = one.font_at(3.0);
    assert_eq!(font.size, 39.0);
    assert_eq!(font.optical_size, OpticalSize::Fixed(13.0));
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
    let path = "    <path d=\"M1 2 L3 4 L5 6 Z\" fill=\"#102030\"/>\n";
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

#[test]
fn a_drawing_grows_with_its_scale_at_once() {
    fn view(state: &(Picture, f32), _: &mut Cx<(Picture, f32)>) -> El {
        state.0.el(state.1)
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
