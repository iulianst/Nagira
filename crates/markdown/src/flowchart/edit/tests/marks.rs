//! What a new shape, kind or direction writes, byte for byte, and what one arrow of a list gets.

use super::*;
use crate::flowchart::{Head, Line};

/// `code` after `action`, which is about the part `own` if there is one.
fn done(code: &str, action: &Action, own: Option<ChartPart>) -> Result<String, Refused> {
    let chart = read(code, &LIMITS).unwrap_or_else(|unread| panic!("{unread:?}: {code:?}"));
    let changed = change(code, &chart, action, &LIMITS)?;
    assert_eq!(changed.part, own);
    let after = apply(code, &changed.changes).expect("changes in order");
    let again = read(&after, &LIMITS);
    assert_eq!(again.as_ref(), Ok(&changed.chart), "{after}");
    Ok(after)
}

fn number(code: &str, name: &str) -> u32 {
    let chart = read(code, &LIMITS).expect("a chart");
    match part(&chart, name) {
        ChartPart::Box(number) | ChartPart::Arrow(number) => number,
    }
}

/// Checks rows with the lines below `graph TD`, a box, its new shape and the lines after that.
#[track_caller]
fn check_shapes(rows: &[(&str, &str, Offered, &str)]) {
    for (before, name, to, after) in rows {
        let code = format!("graph TD\n{before}");
        let own = number(&code, name);
        let made = done(&code, &Action::Shape(own, *to), Some(ChartPart::Box(own)));
        assert_eq!(made, Ok(format!("graph TD\n{after}")), "{to:?} in {before}");
    }
}

#[test]
fn shapes() {
    use Offered::*;
    check_shapes(&[
        ("A[One]", "A", Diamond, "A{One}"),
        ("A --> B", "B", Circle, "A --> B((B))"),
        ("A[(db)]", "A", Pill, "A([db])"),
        ("A[/One/]", "A", Rectangle, "A[One]"),
        ("A[a/b/]", "A", Slanted, r#"A[/"a/b/"/]"#),
        (r#"A[/"C:\P (x)"/]"#, "A", Rectangle, r#"A["C:\P (x)"]"#),
        (r"A[a\]", "A", Slanted, r"A[/a\/]"),
        (
            r#"A@{ shape: docs, label: "x" }"#,
            "A",
            Diamond,
            r#"A@{ shape: diam, label: "x" }"#,
        ),
        // It has the shape already.
        ("A", "A", Rectangle, "A"),
        ("A[/One]", "A", Rectangle, "A[/One]"),
        (
            "A@{ shape: database }",
            "A",
            Cylinder,
            "A@{ shape: database }",
        ),
        // The last marks give the shape. The blanks and the class stay.
        (
            "A[One]\nA( Two ):::hot",
            "A",
            Hexagon,
            "A[One]\nA{{ Two }}:::hot",
        ),
        ("A&B", "B", Rounded, "A & B(B)"),
        // The first or the last sign would be a part of the marks.
        ("A(/x)", "A", Rectangle, r#"A["/x"]"#),
        (r"A{\x}", "A", Rectangle, r#"A["\x"]"#),
        ("A( /x)", "A", Rectangle, "A[ /x]"),
        ("A[-x-]", "A", Rounded, r#"A("-x-")"#),
        ("A[-x-]", "A", Circle, r#"A(("-x-"))"#),
        ("A[-x-]", "A", Pill, "A([-x-])"),
        ("A(/~~~x)", "A", Slanted, r#"A[/"/~~~x"/]"#),
        // Only slanted marks can have a blank before a quote mark.
        (r#"A[/ "x" /]"#, "A", Rounded, r#"A("x" )"#),
        (r#"A[\ "x" \]"#, "A", Slanted, r#"A[/ "x" /]"#),
        // To Mermaid the quotes in a tag are others, and end no text.
        (
            r#"A[<b class="k">x</b>]"#,
            "A",
            Rounded,
            r#"A(<b class="k">x</b>)"#,
        ),
        // Empty quotes need a blank beside them.
        (r#"A[/ ""/]"#, "A", Pill, r#"A([ ""])"#),
        (r#"A{{ ""}}"#, "A", Rectangle, r#"A[ ""]"#),
        (r#"A(( "``"))"#, "A", Diamond, r#"A{ "``"}"#),
        // The engine reads brackets in a text, and Mermaid does not.
        ("A[a (b)]", "A", Diamond, r#"A{"a (b)"}"#),
        ("A[/One]", "A", Diamond, r#"A{"/One"}"#),
        // Settings without a shape get one, and quotes stay.
        (
            r#"A@{ label: "x" }"#,
            "A",
            Pill,
            r#"A@{ label: "x", shape: stadium }"#,
        ),
        (
            "A@{ shape: \"docs\" }",
            "A",
            Slanted,
            "A@{ shape: \"lean-r\" }",
        ),
        (
            "A[One]\nA@{ shape: docs }",
            "A",
            Circle,
            "A[One]\nA@{ shape: circle }",
        ),
    ]);
    for code in [
        "graph TD\nA@{ icon: \"fa:x\" }",
        "graph TD\nA --> s\nsubgraph s\nend",
    ] {
        let chart = read(code, &LIMITS).expect("a chart");
        let own = chart.boxes().len() as u32 - 1;
        assert!(!chart.takes_shape(own));
        let made = done(code, &Action::Shape(own, Diamond), None);
        assert_eq!(made, Err(Refused::Unwritable));
    }
}

/// Each offered shape has marks and a name of its own, and is found by both.
#[test]
fn offered_shapes() {
    for own in Offered::ALL {
        let bare = format!(
            "graph TD\nA{}",
            if own == Offered::Rectangle { "(x)" } else { "" }
        );
        let after = done(&bare, &Action::Shape(0, own), Some(ChartPart::Box(0)));
        let after = after.expect("a shape");
        let chart = read(&after, &LIMITS).expect("a chart");
        assert_eq!(Offered::of(&chart.boxes()[0].shape), Some(own), "{after}");
        let named = "graph TD\nA@{ shape: docs }";
        let after = done(named, &Action::Shape(0, own), Some(ChartPart::Box(0)));
        let after = after.expect("a shape");
        let chart = read(&after, &LIMITS).expect("a chart");
        assert_eq!(Offered::of(&chart.boxes()[0].shape), Some(own), "{after}");
    }
    assert_eq!(Offered::of(&Shape::Flag), None);
    assert_eq!(Offered::of(&Shape::Named("docs".to_owned())), None);
}

const TO: ArrowKind = ArrowKind {
    line: Line::Solid,
    start: Head::None,
    end: Head::Arrow,
};

fn line(line: Line) -> ArrowKind {
    ArrowKind { line, ..TO }
}

fn heads(start: Head, end: Head) -> ArrowKind {
    ArrowKind { start, end, ..TO }
}

/// Checks rows with the lines below `graph TD`, the number of an arrow, its new kind and the lines after that.
#[track_caller]
fn check_kinds(rows: &[(&str, u32, ArrowKind, &str)]) {
    for (before, own, kind, after) in rows {
        let code = format!("graph TD\n{before}");
        let made = done(
            &code,
            &Action::Kind(*own, *kind),
            Some(ChartPart::Arrow(*own)),
        );
        assert_eq!(
            made,
            Ok(format!("graph TD\n{after}")),
            "{kind:?} in {before}"
        );
    }
}

#[test]
fn kinds() {
    let dotted = line(Line::Dotted);
    let thick = line(Line::Thick);
    let both = heads(Head::Arrow, Head::Arrow);
    let none = heads(Head::None, Head::None);
    let round = heads(Head::None, Head::Round);
    let rounds = heads(Head::Round, Head::Round);
    check_kinds(&[
        ("A --> B", 0, dotted, "A -.-> B"),
        ("A --> B", 0, thick, "A ==> B"),
        ("A --> B", 0, both, "A <--> B"),
        ("A --> B", 0, none, "A --- B"),
        ("A -- yes --> B", 0, dotted, "A -. yes .-> B"),
        ("A -- v1.2 --> B", 0, dotted, r#"A -. "v1.2" .-> B"#),
        ("A -- a=b --> B", 0, thick, r#"A == "a=b" ==> B"#),
        (
            "A --o B",
            0,
            ArrowKind {
                line: Line::Thick,
                ..round
            },
            "A ==o B",
        ),
        ("A ---> B", 0, dotted, "A -..-> B"),
        // The heads change, and a text between the marks stays.
        ("A -- v1.2 --> B", 0, none, "A -- v1.2 --- B"),
        ("A -- v1.2 --> B", 0, both, "A <-- v1.2 --> B"),
        ("A -. x .- B", 0, line(Line::Solid), "A -- x --> B"),
        ("A -.xy.-> B", 0, line(Line::Solid), "A -- xy--> B"),
        ("A -- \"v1.2\" --> B", 0, dotted, "A -. \"v1.2\" .-> B"),
        (
            r#"A -. "a"="" .-> B"#,
            0,
            thick,
            r#"A == "a#quot;=#quot;" ==> B"#,
        ),
        ("A -->|v1.2| B", 0, dotted, "A -.->|v1.2| B"),
        (
            r#"A -- <b class="k">x</b> --> B"#,
            0,
            dotted,
            r#"A -. <b class="k">x</b> .-> B"#,
        ),
        (
            r#"A -- "<b class="k">v1.2</b>" --> B"#,
            0,
            dotted,
            r#"A -. "<b class="k">v1.2</b>" .-> B"#,
        ),
        (
            r#"A -- "<b class="k">x</b> (y)" --> B"#,
            0,
            thick,
            r#"A == "<b class="k">x</b> (y)" ==> B"#,
        ),
        ("A ~~~|x| B", 0, dotted, "A -.->|x| B"),
        ("A e1@--> B", 0, thick, "A e1@==> B"),
        // It is as long as before, also where the engine counts no further.
        ("A ------------> B", 0, none, "A ------------- B"),
        ("A -...- B", 0, line(Line::Thick), "A ====> B"),
        // The engine reads no long dotted one behind a text.
        ("A -- yes --->  B", 0, dotted, "A -..->|yes| B"),
        (
            r#"A -- "$$\nu$$ a\nb" ---> B"#,
            0,
            dotted,
            r#"A -..->|"$$\nu$$ a\nb"| B"#,
        ),
        ("A -- (x) ---> B", 0, dotted, "A -..->|\"(x)\"| B"),
        ("A -- a@b ---> B", 0, dotted, "A -..->|\"a@b\"| B"),
        ("A -- ~~~a ---> B", 0, dotted, "A -..->|\"~~~a\"| B"),
        // A letter must not touch another one.
        ("A-->oB", 0, none, "A--- oB"),
        ("A-->B", 0, round, "A--o B"),
        ("A-->B", 0, rounds, "A o--o B"),
        ("A-->|x|B", 0, rounds, "A o--o|x|B"),
        ("A e1@--> B", 0, rounds, "A e1@o--o B"),
        // Nothing to do.
        ("A --> B", 0, TO, "A --> B"),
    ]);
    // To Mermaid two heads that are not the same are one, and the editor makes no unseen line.
    for kind in [
        heads(Head::Arrow, Head::Round),
        heads(Head::Arrow, Head::None),
        line(Line::Unseen),
    ] {
        let made = done("graph TD\nA --> B", &Action::Kind(0, kind), None);
        assert_eq!(made, Err(Refused::Unwritable), "{kind:?}");
    }
}

#[test]
fn directions() {
    use Direction::*;
    for (before, to, after) in [
        ("graph TD", Right, "graph LR"),
        ("graph TD;", Right, "graph LR;"),
        ("graph", Right, "graph LR"),
        ("graph\nA", Up, "graph BT\nA"),
        ("graph >\nA", Left, "graph RL\nA"),
        ("graph TB\nA", Down, "graph TB\nA"),
        (
            "graph TD\ndirection RL\nA",
            Right,
            "graph LR\ndirection LR\nA",
        ),
        (
            "graph LR\ndirection RL\nA",
            Down,
            "graph TD\ndirection TB\nA",
        ),
        (
            "graph TD\ndirection RL\nA",
            Down,
            "graph TD\ndirection TB\nA",
        ),
        // One in a subgraph is of that alone. One behind an arrow does not count, but says the same then.
        (
            "graph TD\nA --> B\nsubgraph s\ndirection RL\nC\nend\ndirection BT",
            Right,
            "graph LR\nA --> B\nsubgraph s\ndirection RL\nC\nend\ndirection LR",
        ),
    ] {
        let made = done(before, &Action::Direction(to), None);
        assert_eq!(made.as_deref(), Ok(after), "{to:?} in {before}");
    }
    // The word is no direction, and belongs to the chart.
    let made = done("graph A\nB", &Action::Direction(Right), None);
    assert_eq!(made, Err(Refused::Unwritable));
}

/// `code` after the arrow with this number got `text`.
fn texted_arrow(code: &str, own: u32, text: &str) -> Result<String, Refused> {
    let own = ChartPart::Arrow(own);
    done(code, &Action::Text(own, text.to_owned()), Some(own))
}

#[test]
fn one_arrow_of_a_list() {
    let dotted = line(Line::Dotted);
    check_kinds(&[
        ("A & B --> C", 0, dotted, "A & B\nA -.-> C\nB --> C"),
        ("A&B-->C", 1, dotted, "A&B\nA -->C\nB -.->C"),
        // What a box says stays where it is said.
        (
            "A[One]:::hot --> B & C[Two] --> D",
            1,
            dotted,
            "A[One]:::hot\nA --> B\nA -.-> C\nB & C[Two] --> D",
        ),
        ("A --> B & C", 0, dotted, "A -.-> B\nA --> C"),
        // The name of an arrow is that of the last box before it to the first one behind it.
        (
            "A & B e1@--> C\ne1@{ animate: true }",
            1,
            dotted,
            "A & B\nA --> C\nB e1@-.-> C\ne1@{ animate: true }",
        ),
        (
            "A & B e1@--> C\ne1@{ animate: true }",
            0,
            dotted,
            "A & B\nA -.-> C\nB e1@--> C\ne1@{ animate: true }",
        ),
    ]);
    for (before, own, text, after) in [
        ("A & B --> C", 1, "yes", "A & B\nA --> C\nB -->|yes| C"),
        (
            "A & B --> C\nlinkStyle 1 x",
            0,
            "yes",
            "A & B\nA -->|yes| C\nB --> C\nlinkStyle 1 x",
        ),
        ("A & B -->|no| C", 0, "", "A & B\nA --> C\nB -->|no| C"),
        (
            "A & B -- no --> C",
            0,
            "yes",
            "A & B\nA -- yes --> C\nB -- no --> C",
        ),
        (
            "X; A & B --> C",
            0,
            "yes",
            "X; A & B; A -->|yes| C; B --> C",
        ),
        (
            "A & B --> C & D",
            2,
            "f(x)",
            "A & B\nA --> C & D\nB -->|\"f(x)\"| C\nB --> D",
        ),
    ] {
        let made = texted_arrow(&format!("graph TD\n{before}"), own, text);
        assert_eq!(
            made,
            Ok(format!("graph TD\n{after}")),
            "{text:?} in {before}"
        );
    }
    // As for a delete.
    let counted = "graph TD\na.b --> c\nA & B --> C\nlinkStyle 0 x";
    assert_eq!(texted_arrow(counted, 0, "x"), Err(Refused::Counted));
    let unclear = "graph TD\nB & A & B e1@--> C";
    assert_eq!(texted_arrow(unclear, 0, "x"), Err(Refused::Unwritable));
}
