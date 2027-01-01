//! What each new box and arrow writes, byte for byte.

use super::*;
use crate::flowchart::End;
use crate::flowchart::edit::insert::free_name;

/// What is made: an arrow between two boxes, a box behind one, or a box alone.
#[derive(Clone, Copy, Debug)]
enum New {
    Arrow(&'static str, &'static str),
    From(&'static str),
    Alone,
}

/// `code` after `new`, and the part that is new.
fn made(code: &str, new: New) -> Result<String, Refused> {
    let chart = read(code, &LIMITS).unwrap_or_else(|unread| panic!("{unread:?}: {code:?}"));
    let number = |name| match part(&chart, name) {
        ChartPart::Box(number) | ChartPart::Arrow(number) => number,
    };
    let action = match new {
        New::Arrow(from, to) => Action::Connect {
            from: number(from),
            to: number(to),
        },
        New::From(from) => Action::NewFrom(number(from)),
        New::Alone => Action::NewAlone,
    };
    let changed = change(code, &chart, &action, &LIMITS)?;
    let after = apply(code, &changed.changes).expect("changes in order");
    assert_eq!(
        read(&after, &LIMITS).as_ref(),
        Ok(&changed.chart),
        "{after}"
    );
    match (new, changed.part) {
        (New::Arrow(from, to), Some(ChartPart::Arrow(own))) => {
            let own = &changed.chart.arrows()[own as usize];
            let name = |end| match end {
                End::Box(number) => &*changed.chart.boxes()[number as usize].name,
                End::Subgraph(_) => panic!("no box: {after}"),
            };
            assert_eq!([name(own.from), name(own.to)], [from, to], "{after}");
        }
        (New::From(_) | New::Alone, Some(ChartPart::Box(own))) => {
            assert_eq!(changed.chart.boxes()[own as usize].text, "New", "{after}");
        }
        (_, own) => panic!("{own:?}: {after}"),
    }
    Ok(after)
}

/// Checks rows with the lines below `graph TD`, what is made, and the lines after that.
#[track_caller]
fn check(rows: &[(&str, New, &str)]) {
    for (before, new, after) in rows {
        let code = |lines: &str| format!("graph TD\n{lines}");
        assert_eq!(
            made(&code(before), *new),
            Ok(code(after)),
            "{new:?} in {before}"
        );
    }
}

#[test]
fn new_statements() {
    check(&[
        (
            "A --> B\nA --> C",
            New::Arrow("B", "C"),
            "A --> B\nA --> C\nB --> C",
        ),
        ("A --> B", New::Arrow("A", "A"), "A --> B\nA --> A"),
        (
            "    A --> B",
            New::From("B"),
            "    A --> B\n    B --> C[New]",
        ),
        (
            "subgraph s\nA --> B\nend\nA --> C\nlinkStyle 1 x",
            New::From("B"),
            "subgraph s\nA --> B\nB --> D[New]\nend\nA --> C\nlinkStyle 2 x",
        ),
        (
            "A --> B\nlinkStyle 1 x",
            New::Arrow("A", "A"),
            "A --> B\nlinkStyle 2 x\nA --> A",
        ),
        (
            "A --> B\nlinkStyle 5 x",
            New::Arrow("A", "A"),
            "A --> B\nlinkStyle 5 x\nA --> A",
        ),
        (
            "subgraph s\nA --> B\nend",
            New::Arrow("A", "B"),
            "subgraph s\nA --> B\nend\nA --> B",
        ),
        (
            "A --> B\nclassDef hot fill:red",
            New::Arrow("B", "A"),
            "A --> B\nclassDef hot fill:red\nB --> A",
        ),
        ("subgraph s\nA", New::Alone, "B[New]\nsubgraph s\nA"),
        (
            "start1 --> n1",
            New::From("n1"),
            "start1 --> n1\nn1 --> n2[New]",
        ),
        ("A[see B]", New::From("A"), "A[see B]\nA --> C[New]"),
    ]);
    for (before, new, after) in [
        (
            "graph TD; A-->B; subgraph s; C-->D; end",
            New::From("D"),
            "graph TD; A-->B; subgraph s; C-->D; D --> E[New]; end",
        ),
        ("flowchart TD", New::Alone, "flowchart TD\n    A[New]"),
    ] {
        assert_eq!(made(before, new).as_deref(), Ok(after));
    }
    let counted = "graph TD\na.b --> c\nA --> B\nlinkStyle 0 x";
    for new in [New::Arrow("B", "A"), New::From("A")] {
        assert_eq!(made(counted, new), Err(Refused::Counted));
    }
    // A box alone is no arrow, so the numbers stay.
    assert!(made(counted, New::Alone).is_ok());
    let boxes: Vec<String> = (0..LIMITS.items).map(|own| format!("b{own}")).collect();
    let full = format!("graph TD\n{}", boxes.join("\n"));
    assert_eq!(made(&full, New::Alone), Err(Refused::TooLarge));
}

/// Other places, and what the tables of the plan do not have.
#[test]
fn other_places_of_a_statement() {
    check(&[
        // The end of the line and what is behind it stay.
        ("A --> B;\n", New::From("B"), "A --> B;\nB --> C[New]\n"),
        (
            "A --> B\n\n%% note\n",
            New::From("B"),
            "A --> B\nB --> C[New]\n\n%% note\n",
        ),
        (
            "\tA --> B \r\n\tB --> C\r\n",
            New::Alone,
            "\tA --> B \r\n\tB --> C\n\tD[New]\r\n",
        ),
        ("A\rB", New::Arrow("A", "B"), "A\rB\nA --> B"),
        // On a line with other statements.
        ("A; B", New::Arrow("A", "B"), "A; B\nA --> B"),
        (
            "  A; subgraph s; B; end",
            New::From("A"),
            "  A; subgraph s; B; end\n  A --> C[New]",
        ),
        (
            "subgraph s; B; end; subgraph t\nC",
            New::Alone,
            "subgraph s; B; end; D[New]; subgraph t\nC",
        ),
        // A line that is not understood is one too.
        ("A\na.b", New::From("A"), "A\na.b\nA --> B[New]"),
        // An arrow to an empty subgraph, which has a box of its own until it gets one.
        (
            "subgraph s\nend\nA --> s",
            New::From("s"),
            "subgraph s\nend\nA --> s\ns --> B[New]",
        ),
        (
            "subgraph s\nend\ns --> A",
            New::Arrow("A", "s"),
            "subgraph s\nend\ns --> A\nA --> s",
        ),
        // The inner one of two, and one that has a subgraph at its end.
        (
            "subgraph s\nA\nsubgraph t\nB\nend\nend",
            New::From("B"),
            "subgraph s\nA\nsubgraph t\nB\nB --> C[New]\nend\nend",
        ),
        (
            "subgraph s\nA\nsubgraph t\nB\nend\nend",
            New::From("A"),
            "subgraph s\nA\nsubgraph t\nB\nend\nA --> C[New]\nend",
        ),
        // A `direction` line counts only before the first arrow.
        (
            "subgraph s\n  A\nend\ndirection LR",
            New::From("A"),
            "subgraph s\n  A\n  B[New]\nend\ndirection LR\nA --> B",
        ),
        (
            "direction LR\nA",
            New::From("A"),
            "direction LR\nA\nA --> B[New]",
        ),
        // Each number behind the new arrow goes one up.
        (
            "subgraph s\nA --> B\nend\nB --> C & D\nlinkStyle 0,1,2 x\nlinkStyle default y",
            New::From("A"),
            "subgraph s\nA --> B\nA --> E[New]\nend\nB --> C & D\nlinkStyle 0,2,3 x\nlinkStyle default y",
        ),
        (
            "linkStyle 0 x\nA",
            New::Arrow("A", "A"),
            "linkStyle 1 x\nA\nA --> A",
        ),
    ]);
    for (before, new, after) in [
        ("graph\nA", New::Alone, "graph\nA\nB[New]"),
        (
            "graph TD; subgraph s; A",
            New::Alone,
            "graph TD; B[New]; subgraph s; A",
        ),
        (
            "---\ntitle: T\n---\ngraph TD;\n",
            New::Alone,
            "---\ntitle: T\n---\ngraph TD;\n    A[New]\n",
        ),
        (
            "%% x\ngraph TD\n%% y",
            New::Alone,
            "%% x\ngraph TD\n    A[New]\n%% y",
        ),
    ] {
        assert_eq!(made(before, new).as_deref(), Ok(after));
    }
}

#[test]
fn free_names() {
    for (lines, name) in [
        ("", "A"),
        ("A --> B", "C"),
        ("B --> D", "E"),
        ("Z", "A"),
        ("Y --> Z\nstyle A x", "B"),
        ("A --> one", "n1"),
        ("A --> n1\n%% n2, n3", "n4"),
        ("É", "n1"),
        ("A --> AB", "n1"),
    ] {
        let code = format!("graph TD\n{lines}");
        let chart = read(&code, &LIMITS).expect("a chart");
        assert_eq!(free_name(&code, &chart), name, "{lines}");
    }
    // All capitals are taken.
    let all: Vec<String> = ('A'..='Z').map(String::from).collect();
    let code = format!("graph TD\n{}", all.join("\n"));
    let chart = read(&code, &LIMITS).expect("a chart");
    assert_eq!(free_name(&code, &chart), "n1");
}

/// The engine would read what is written, but Mermaid would show no chart any more.
#[test]
fn what_mermaid_refuses_is_not_written() {
    for (lines, new) in [
        ("A --> call[Phone]", New::From("call")),
        ("A --> call[Phone]", New::Arrow("call", "A")),
        ("A --> call[Phone]", New::Arrow("A", "call")),
        ("A --> click[x]", New::Arrow("A", "click")),
        ("A --> 1href[x]", New::From("1href")),
        // Names that each object of JavaScript has.
        ("constructor[x]\nA", New::Arrow("A", "A")),
        ("toString[x]", New::From("toString")),
        ("subgraph constructor\nB\nend\nA", New::From("A")),
        ("subgraph \"valueOf\"\nend\nA", New::Arrow("A", "A")),
    ] {
        let code = format!("graph TD\n{lines}");
        assert_eq!(made(&code, new), Err(Refused::Unwritable), "{lines}");
    }
    check(&[
        (
            "A --> call[Phone]",
            New::From("A"),
            "A --> call[Phone]\nA --> n1[New]",
        ),
        (
            "A --> recall[x]",
            New::From("recall"),
            "A --> recall[x]\nrecall --> n1[New]",
        ),
        ("toString[x]", New::Alone, "toString[x]\nn1[New]"),
        // It is refused already.
        ("call --> A", New::From("A"), "call --> A\nA --> n1[New]"),
        (
            "constructor --> A",
            New::From("A"),
            "constructor --> A\nA --> n1[New]",
        ),
    ]);
}

/// Mermaid 11 draws none if the subgraph is empty, and has other rules for that.
#[test]
fn a_subgraph_gets_no_arrow_to_itself() {
    for (lines, name) in [
        ("subgraph s\nend\nA --> s", "s"),
        ("s[x]\nsubgraph s\nend", "s"),
        ("s[x]\nsubgraph s\nB\nend", "s"),
        ("subgraph \"s\"\nend\nA --> s", "s"),
        ("subgraph \"s\"[T]\nend\nA --> s", "s"),
        ("subgraph \"`s`\"\nend\nA --> s", "s"),
        ("s[x]\nsubgraph s\nend\nsubgraph s \nA\nend", "s"),
        ("subgraph one two\nend\nA --> subGraph0", "subGraph0"),
        ("subGraph0[x]\nsubgraph  s\nend", "subGraph0"),
    ] {
        let code = format!("graph TD\n{lines}");
        let new = New::Arrow(name, name);
        assert_eq!(made(&code, new), Err(Refused::Unwritable), "{lines}");
    }
    check(&[
        (
            "subgraph s\nA\nend",
            New::Arrow("A", "A"),
            "subgraph s\nA\nend\nA --> A",
        ),
        // A box can have many.
        (
            "subgraph s\nA --> A\nend",
            New::Arrow("A", "A"),
            "subgraph s\nA --> A\nend\nA --> A",
        ),
        // The name of the subgraph is `s-`.
        (
            "subgraph s-\nend\ns",
            New::Arrow("s", "s"),
            "subgraph s-\nend\ns\ns --> s",
        ),
    ]);
}

/// The `>` of a new arrow would end a tag that is open there, and Mermaid would read a text behind it in another way.
#[test]
fn a_new_arrow_ends_no_tag() {
    let open = "subgraph s\nA[\"<b x\"]\nend\nB[\"y=\"a\"\"]\nB --> D";
    // The box goes into the subgraph, and the arrow behind the tag.
    let apart = "subgraph s\nA[\"<b x\"]\nE[New]\nend\nB[\"y=\"a\"\"]\nB --> D\nA --> E";
    check(&[
        (open, New::From("A"), apart),
        (
            "A[\"<b x\"]\nB",
            New::From("A"),
            "A[\"<b x\"]\nB\nA --> C[New]",
        ),
    ]);
}

/// In a tag, Mermaid makes each `="a"` a `='a'`. Without another `"` in the tag it leaves a `="` as it is, so the tag can
/// go or end elsewhere.
#[test]
fn quotes_in_a_tag_stay_as_mermaid_reads_them() {
    let code = "graph TD\nA[\"x<y\"]\nB[\"n=\"] --> C";
    let after = "graph TD\nA[\"x is less\"]\nB[\"n=\"] --> C";
    assert_eq!(texted(code, "A", "x is less").as_deref(), Ok(after));
    let quoted = "graph TD\nA[\"<b x\"]\nB[\"y=\"a\"\"] --> C";
    assert_eq!(texted(quoted, "A", "x"), Err(Refused::Unwritable));
    // The quotes that the text needs would be the end of an older one.
    let ended = "graph TD\n%% <b y=\"\nA[x]\n%% \"\nA --> B";
    assert_eq!(texted(ended, "A", "(x)"), Err(Refused::Unwritable));
    let kept = "graph TD\nA[\"<b y=\"a\">z</b>\"]";
    let after = "graph TD\nA[<b y=\"a\">k</b>]";
    assert_eq!(texted(kept, "A", "<b y=\"a\">k</b>").as_deref(), Ok(after));
    check(&[
        (
            "subgraph s\nA[\"x<y\"]\nend\nB[\"n=\"] --> C",
            New::From("A"),
            "subgraph s\nA[\"x<y\"]\nA --> D[New]\nend\nB[\"n=\"] --> C",
        ),
        (
            "%% <b y=\"a\"\nA",
            New::From("A"),
            "%% <b y=\"a\"\nA\nA --> B[New]",
        ),
    ]);
}

/// Numbers of an older chart.
#[test]
fn a_box_that_is_not_there_gets_no_arrow() {
    let code = "graph TD\nA --> B";
    let chart = read(code, &LIMITS).expect("a chart");
    for action in [
        Action::NewFrom(2),
        Action::Connect { from: 0, to: 2 },
        Action::Connect { from: 2, to: 0 },
    ] {
        let made = change(code, &chart, &action, &LIMITS);
        assert_eq!(made, Err(Refused::Unwritable), "{action:?}");
    }
}

#[test]
fn the_first_box() {
    for (code, after) in [
        ("", "flowchart TD\n    A[New]"),
        ("\n", "\nflowchart TD\n    A[New]"),
        ("%% note", "%% note\nflowchart TD\n    A[New]"),
        ("%% note\n\n", "%% note\n\nflowchart TD\n    A[New]"),
        (
            "%%{init: {\"theme\": \"dark\"}}%%",
            "%%{init: {\"theme\": \"dark\"}}%%\nflowchart TD\n    A[New]",
        ),
        (
            "---\ntitle: x\n---",
            "---\ntitle: x\n---\nflowchart TD\n    A[New]",
        ),
    ] {
        let made = first_box(code, &LIMITS).expect("a box");
        assert_eq!(made.code, after, "{code:?}");
        assert_eq!(made.part, Some(ChartPart::Box(0)));
        assert_eq!(read(after, &LIMITS).as_ref(), Ok(&made.chart));
        assert_eq!(made.chart.boxes()[0].text, "New");
    }
    // One that has a header, another type, a comment that hides what follows, and no room.
    let full = format!("%% {}", "x".repeat(900));
    let full = [&*full; 37].join("\n");
    for (code, refused) in [
        ("flowchart LR", Refused::Unwritable),
        ("pie", Refused::Unwritable),
        ("%%{init: {", Refused::Unwritable),
        ("---\ntitle: x", Refused::Unwritable),
        (&full[..LIMITS.bytes - 9], Refused::TooLarge),
    ] {
        assert_eq!(first_box(code, &LIMITS).err(), Some(refused));
    }
}
