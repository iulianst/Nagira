//! What each action writes, byte for byte.

mod delete;
mod insert;
mod texts;

use super::*;
use crate::flowchart::label::shown;

/// Those of the app.
const LIMITS: Limits = Limits {
    bytes: 32 * 1024,
    line: 1_000,
    items: 400,
    depth: 8,
};

/// The part that a table names: a box by its name, or `-` for the first arrow.
fn part(chart: &Chart, name: &str) -> ChartPart {
    if name == "-" {
        return ChartPart::Arrow(0);
    }
    let own = chart.boxes().iter().position(|own| own.name == name);
    ChartPart::Box(own.expect("a box with this name") as u32)
}

/// What `code` is after the part `name` got `text`.
fn texted(code: &str, name: &str, text: &str) -> Result<String, Refused> {
    let chart = read(code, &LIMITS).unwrap_or_else(|unread| panic!("{unread:?}: {code:?}"));
    let own = part(&chart, name);
    let changed = change(code, &chart, &Action::Text(own, text.to_owned()), &LIMITS)?;
    assert_eq!(changed.part, Some(own));
    let after = apply(code, &changed.changes).expect("changes in order");
    assert_eq!(
        read(&after, &LIMITS).as_ref(),
        Ok(&changed.chart),
        "{after}"
    );
    Ok(after)
}

/// Checks rows with the lines below `graph TD`, a part, its new text and the lines after that. `None` is for a text that
/// cannot be written.
#[track_caller]
fn check(rows: &[(&str, &str, &str, Option<&str>)]) {
    let code = |lines: &str| format!("graph TD\n{lines}");
    for (before, name, text, after) in rows {
        let wanted = after.map(code).ok_or(Refused::Unwritable);
        let made = texted(&code(before), name, text);
        assert_eq!(made, wanted, "{text:?} for {name} in {before}");
    }
}

#[test]
fn texts_of_boxes() {
    check(&[
        ("A[One] --> B", "A", "Two", Some("A[Two] --> B")),
        ("A --> B", "B", "Bee", Some("A --> B[Bee]")),
        (
            "A --> B:::hot --> C",
            "B",
            "Bee",
            Some("A --> B[Bee]:::hot --> C"),
        ),
        (
            "A[One] --> B\nB --> A[Two]",
            "A",
            "Three",
            Some("A[One] --> B\nB --> A[Three]"),
        ),
        ("A[One]", "A", "f(x)", Some(r#"A["f(x)"]"#)),
        ("A[One]", "A", "", Some(r#"A[" "]"#)),
        (
            "A[One]",
            "A",
            "say \"hi\"",
            Some(r#"A["say #quot;hi#quot;"]"#),
        ),
        ("A[One]", "A", "#quot;", Some(r##"A["#35;quot;"]"##)),
        ("A[One]", "A", "end", Some(r#"A["end"]"#)),
        ("A[One]", "A", "a & b", Some(r#"A["a & b"]"#)),
        ("A[One]", "A", "a;b", Some(r#"A["a;b"]"#)),
        ("A[One]", "A", "a --> b", Some(r#"A["a --> b"]"#)),
        ("A[One]", "A", "日本 ok", Some("A[日本 ok]")),
        ("A[One]", "A", r"a\", Some(r#"A["a#92;"]"#)),
        ("A[One]", "A", r"C:\new", Some(r#"A["C:#92;new"]"#)),
        (r#"A["One"]"#, "A", "Two", Some(r#"A["Two"]"#)),
        (r"A[C:\dir]", "A", r"C:\dirs", Some(r"A[C:\dirs]")),
        (
            "A[One]",
            "A",
            "C:\\new\n(x)\\",
            Some(r#"A["C:#92;#8203;new<br>(x)#92;#8203;"]"#),
        ),
        (
            r#"A["C:\temp"] --> B"#,
            "A",
            r"C:\temps",
            Some(r#"A["C:\temps"] --> B"#),
        ),
        (
            r#"A["C:\temp"] --> B"#,
            "B",
            "x",
            Some(r#"A["C:\temp"] --> B[x]"#),
        ),
        (
            "A[One]:::hot",
            "A",
            r"C:\dir [x]",
            Some(r#"A["C:#92;dir [x]"]:::hot"#),
        ),
        (
            "A[/One/]",
            "A",
            r"\\server\a",
            Some(r##"A[/"#92;#92;server#92;a"/]"##),
        ),
        (
            r#"A@{ shape: docs, label: "One" }"#,
            "A",
            r"C:\temp",
            Some(r#"A@{ shape: docs, label: "C:#92;temp" }"#),
        ),
        ("A[One]", "A", "#92;", Some(r##"A["#35;92;"]"##)),
        ("A[One]", "A", "%%{x", None),
        ("A[One]", "A", "a < b", Some(r#"A["a &lt; b"]"#)),
        ("A[One]", "A", "&amp;", Some(r#"A["&amp;amp;"]"#)),
        ("A[One<br/>x]", "A", "One\ntwo", Some("A[One<br/>two]")),
        ("A[One]", "A", "One\ntwo", Some("A[One<br>two]")),
        (r#"A["`**a**`"]"#, "A", "**b**", Some(r#"A["`**b**`"]"#)),
        (
            r#"A["`**a**`"]"#,
            "A",
            r"**b**\",
            Some(r#"A["`**b**#92;`"]"#),
        ),
        (
            "A@{ shape: docs }",
            "A",
            "Papers",
            Some(r#"A@{ shape: docs, label: "Papers" }"#),
        ),
        ("A[One]", "A", "`x", Some("A[`x]")),
        ("A[One]", "A", "`x`", None),
        ("A[One]", "A", "`f(x)", None),
        ("A&B --> C", "A", "One", Some("A[One] & B --> C")),
    ]);
}

#[test]
fn texts_of_arrows() {
    check(&[
        ("A --> B", "-", "yes", Some("A -->|yes| B")),
        // Mermaid 11 refuses more than one blank behind the text.
        ("A -->  B", "-", "yes", Some("A -->|yes| B")),
        ("A --> \t\u{a0}B", "-", "yes", Some("A -->|yes|\u{a0}B")),
        ("A  -->B", "-", "yes", Some("A  -->|yes|B")),
        ("A -->|yes| B", "-", "no", Some("A -->|no| B")),
        ("A -->|yes| B", "-", "", Some("A --> B")),
        (
            "A --> B",
            "-",
            r"C:\dir (x)",
            Some(r#"A -->|"C:#92;dir (x)"| B"#),
        ),
        ("A -- yes --> B", "-", "no", Some("A -- no --> B")),
        ("A -. no .-> B", "-", "", Some("A -.-> B")),
        ("A -. no .-> B", "-", "v1.2", Some(r#"A -. "v1.2" .-> B"#)),
        // One arrow of a list.
        ("A & B --> C", "-", "yes", None),
        ("A & B -->|no| C", "-", "yes", None),
    ]);
}

/// What the tables of the plan do not have: other places, and what only Mermaid minds.
#[test]
fn other_places_of_a_text() {
    check(&[
        // Nothing is written that is there already.
        (r"A[C:\dir]", "A", r"C:\dir", Some(r"A[C:\dir]")),
        ("A[/One]", "A", " /One\n", Some("A[/One]")),
        ("A[ <br>One ]", "A", "\nOne", Some("A[ <br>One ]")),
        ("A", "A", "A", Some("A")),
        // An opener without its closer is a rectangle, and is written as one.
        ("A[/One] --> B", "A", "Two", Some("A[Two] --> B")),
        ("A(\"a\" b)", "A", "/x", Some("A[\"/x\"]")),
        // The new marks and an `&` have a blank between them on both sides.
        ("A & B&C", "B", "x", Some("A & B[x] & C")),
        ("A&B", "B", "x", Some("A & B[x]")),
        ("A&B:::hot&C", "B", "x", Some("A & B[x]:::hot & C")),
        ("A[One]&B", "A", "x", Some("A[x]&B")),
        // In `@{ }` a text always has quotes, since YAML takes some words for more.
        (
            "A@{ label: One, shape: docs }",
            "A",
            "no",
            Some("A@{ label: \"no\", shape: docs }"),
        ),
        (
            "A@{ shape: docs, }",
            "A",
            "x",
            Some("A@{ shape: docs, label: \"x\" }"),
        ),
        ("A@{}", "A", "x", Some("A@{ label: \"x\"}")),
        ("A@{ shape: start }", "A", "x", None),
        ("subgraph s\nend\nA --> s", "s", "x", None),
        // The kind of line break of the text, else the first of the code.
        (
            "A[a<BR />b] --> B[a<br>b]",
            "A",
            "x\ny",
            Some("A[x<BR />y] --> B[a<br>b]"),
        ),
        (
            "A --> B[a<br/>b]",
            "A",
            "x\r\n y\rz",
            Some("A[x<br/>y<br/>z] --> B[a<br/>b]"),
        ),
        ("A[One]", "A", "a\n\nb", Some("A[a<br><br>b]")),
    ]);
}

#[test]
fn other_texts_of_arrows() {
    check(&[
        ("A ~~~ B", "-", "x", Some("A ~~~|x| B")),
        ("A -->|| B", "-", "x", Some("A -->|x| B")),
        ("A -->|\"\"| B", "-", "x", Some("A -->|\"x\"| B")),
        ("A -- a -->|b| B", "-", "c", Some("A -- a -->|c| B")),
        ("A -- a -->|b| B", "-", "", Some("A --> B")),
        ("A <-- a ---> B", "-", "", Some("A <---> B")),
        ("A == a ==> B", "-", "", Some("A ==> B")),
        ("A == a ==> B", "-", "x=1", Some("A == \"x=1\" ==> B")),
        ("A -->  |yes|  B", "-", "", Some("A -->  B")),
        // An `o` or `x` that touches an arrow would be its head for Mermaid.
        ("A --yes--> B", "-", "no", Some("A --no --> B")),
        ("A --yes--> B", "-", "xyz", Some("A -- xyz--> B")),
        ("A --yes--> B", "-", "x o?", Some("A -- x o?--> B")),
        ("A --o|yes|B", "-", "", Some("A --o B")),
        ("A ---|yes|oB", "-", "", Some("A --- oB")),
        ("A ---|yes|B", "-", "", Some("A ---B")),
        ("A -->|yes|oB", "-", "", Some("A -->oB")),
    ]);
}

#[test]
fn each_letter_after_a_backslash() {
    for (place, name, is_box) in [
        ("A[One]", "A", true),
        ("A[\"One\"]", "A", true),
        ("A[/One/]", "A", true),
        ("A@{ shape: docs, label: \"One\" }", "A", true),
        ("A -->|One| B", "-", false),
        ("A -- One --> B", "-", false),
    ] {
        for sign in ('0'..='~').chain('!'..='/') {
            let text = format!("C:\\{sign}ab");
            let written = match sign {
                '"' => "#quot;".to_owned(),
                '<' => "&lt;".to_owned(),
                '&' => "&amp;".to_owned(),
                '\\' => "#92;".to_owned(),
                _ => sign.to_string(),
            };
            let written = format!("\"C:#92;{written}ab\"");
            let wanted = place.replace("\"One\"", "One").replace("One", &written);
            check(&[(place, name, &text, Some(&wanted))]);
            assert_eq!(
                shown(&written, if is_box { Site::Marks } else { Site::Link }),
                text
            );
            if matches!(sign, 'n' | '"') {
                continue;
            }
            for place in ["A[\"C:\\_ab\"]", "A@{ label: \"C:\\_ab\" }"] {
                let code = format!("graph TD\n{}", place.replace('_', &sign.to_string()));
                // For Mermaid a `}` ends the settings only outside of quotes, as here.
                let chart = read(&code, &LIMITS).expect("a chart");
                assert_eq!(chart.boxes()[0].text, text, "{code}");
            }
        }
    }
}

#[test]
fn only_the_text_changes() {
    let code = "graph TD\nA[One]";
    let chart = read(code, &LIMITS).expect("a chart");
    let action = Action::Text(ChartPart::Box(0), "Two".to_owned());
    let changed = change(code, &chart, &action, &LIMITS).expect("an edit");
    let wanted = CodeChange {
        range: ByteRange::new(11, 14),
        text: "Two".to_owned(),
    };
    assert_eq!(changed.changes, [wanted]);
    assert_eq!(changed.chart.boxes()[0].text, "Two");
}

#[test]
fn over_a_limit() {
    let long = |code: &str, len: usize| texted(code, "A", &"x".repeat(len));
    // `A[` and `]` are three bytes.
    assert!(long("graph TD\nA[One]", 997).is_ok());
    assert_eq!(long("graph TD\nA[One]", 998), Err(Refused::TooLarge));
    assert_eq!(long("graph TD\nA[One]", 1 << 20), Err(Refused::TooLarge));
    // What is blank at the ends is left out, so it does not count.
    let blank = " \n".repeat(LIMITS.line);
    let made = texted("graph TD\nA[One]", "A", &format!("{blank}Two{blank}"));
    assert_eq!(made.as_deref(), Ok("graph TD\nA[Two]"));
    let start = "graph TD\nA[One]\n";
    let full = start.to_owned() + &"%% a comment\n".repeat((LIMITS.bytes - start.len()) / 13);
    let free = LIMITS.bytes - full.len();
    assert!(long(&full, free + 3).is_ok());
    assert_eq!(long(&full, free + 4), Err(Refused::TooLarge));
}

/// Its places can be anywhere in the new code.
#[test]
fn the_chart_of_another_code_is_refused() {
    let chart = read("graph TD\nA[One] --> B[Two]", &LIMITS).expect("a chart");
    for code in ["", "graph TD", "graph TD\nA[日本] --> B[日本]"] {
        let action = Action::Text(ChartPart::Box(1), "x".to_owned());
        let made = change(code, &chart, &action, &LIMITS);
        assert_eq!(made, Err(Refused::Unwritable));
    }
}

/// Numbers of an older chart.
#[test]
fn a_part_that_is_not_there_has_no_text() {
    let code = "graph TD\nA --> B";
    let chart = read(code, &LIMITS).expect("a chart");
    for own in [ChartPart::Box(2), ChartPart::Arrow(1)] {
        for text in ["x", ""] {
            let made = change(code, &chart, &Action::Text(own, text.to_owned()), &LIMITS);
            assert_eq!(made, Err(Refused::Unwritable));
        }
    }
}

/// The marks of Markdown and the shape are a part of what a box says.
#[test]
fn a_way_that_says_something_else_is_seen() {
    let of = |code: &str| {
        let chart = read(code, &LIMITS).expect("a chart");
        format!("{:?}", Meaning::of(code, &chart))
    };
    let one = of("graph TD\nA[\"a\"] --> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b");
    for other in [
        "graph TD\nA[\"`a`\"] --> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b",
        "graph TD\nA(\"a\") --> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b",
        "graph TD\nA[\"a\"]:::c --> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b",
        "graph TD\nA[\"a\"] ---> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b",
        "graph TD\nA[\"a\"] --> B\nstyle B x\nlinkStyle 0 y\nclassDef c z\na.b",
        "graph TD\nA[\"a\"] --> B\nstyle A x\nlinkStyle 1 y\nclassDef c z\na.b",
        "graph TD\nA[\"a\"] --> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.c",
        "graph LR\nA[\"a\"] --> B\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b",
        "graph TD\nsubgraph s\nA[\"a\"] --> B\nend\nstyle A x\nlinkStyle 0 y\nclassDef c z\na.b",
    ] {
        assert_ne!(of(other), one, "{other}");
    }
}
