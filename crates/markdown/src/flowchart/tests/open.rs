use super::{LIMITS, chart};
use crate::flowchart::{Unread, read};

/// Lines that Mermaid or the engine does not read to their end, or not alike.
const OPEN: &[&str] = &[
    "A[\"one",
    "A[one",
    "B@{",
    "A -->|yes",
    "A -- text",
    "--> C",
    "A -->",
    "accDescr {",
    "accDescr:",
    "accTitle:",
    "direction",
    "click",
    "click A",
    "click A href",
    // For the engine.
    "A -- x; y --> B",
    "A>x #gt; y] --> B",
    "A[\"C:\\dir\\\"] --> B",
    // The same behind something that is not understood.
    "a.b -- x; y --> B",
    "a.b[one",
    "a.b[\"C:\\\"]; A --> B",
    "click A \"C:\\\"; A --> B",
    "accDescr: a; B --> C",
    "accDescr { a } B --> C",
    "A; accTitle:",
    "x--x C",
    "<--> C",
    ".-> C",
    "A .->",
    "o-->C",
    "A -->|yes|",
    "A --o",
    "A ~~~",
    "A -. a",
    "A -.. B",
    "A == a",
    "A -.> b .-> C",
    "A ==- b ==> C",
    "A --. b --> C",
    "A--xB",
    "A([x)",
    "A[(x]",
    "A((x)",
    "A>one",
    "A[5\" wide]",
    "A[\"`one\"]",
    "A -- \"x --> B",
    "A -->|\"x| B",
    "style A fill:url(x",
    "subgraph \"one",
    "click A call",
    "click A call f",
    "click A call f(",
    "A[x].->",
    "a->b]",
    "v1.-b",
    "style A fill:red;B",
    "title",
    "title: A",
    "title & B",
    "title --> B",
    "accTitle --> B",
    "accDescr & B",
    "direction --> B",
    "A(x) --> B[y].->",
    "Café.->",
    "A --> 7.->",
    "A,.->",
    "default.-",
    "title -->",
    "title -- x; y --> B",
    "title & A -->",
    "title:::hot -->",
    "title:A -->",
    "title e1@-->",
    "direction -->",
    "direction:-->",
    "accTitle -->",
    "accDescr & A -- x",
    // A description for Mermaid, and a box for the engine.
    "accDescr{ a flow }",
    // A name can end with these signs.
    "A->B",
    "A.>B",
    "A&>B",
    "subgraph Tom #amp; Jerry",
    "style A fill:#333;B",
    "classDef hot fill:#f96; class A hot",
    // Mermaid sees nothing but the direction.
    "direction LR; A --> B",
    "A --> B; direction LR",
    "subgraph s; direction  TB",
    "A[Turn direction LR] --> B",
    "click A f; direction LR; A --> B",
    // A color can take the `;` along, so nothing can follow it.
    "style A fill:#333;B",
    "classDef hot fill:#f96,stroke-width:2px; C",
    "A --> B; style A fill:#fff,stroke:red; C",
    "style A fill:#;f9f",
    "click:::hot-->",
    "click:::hot",
    "A --> ->B",
    "A & -> B",
    "A --x -> B",
    // The two do not name the same boxes.
    "A-==>B",
    "A..b",
    "A.-b",
    "A---.b",
    "A(-one-)",
    "A[|x:y|one]",
    "A -. a -.-> B",
    "A -- a<--> B",
    "A; %% --> B",
    // Mermaid reads these settings as YAML.
    "A@{ shape: docs, label: 'Hello, world' }",
    "A@{ \"shape\": \"docs\" }",
    "A@{ label: \"One\" two }",
    "A@{ shape: docs, label: One # two }",
    // Mermaid reads the next line as a part of the title.
    "subgraph Front end",
    "subgraph end",
    "subgraph 1end",
    "subgraph Where to click next",
    "subgraph \"\" end",
    // It reads a new statement right behind an `end`.
    "end B",
    "end B[x",
    "end&B",
    "end-1 --> B",
    "endé --> B",
    "end %%-->",
    // These are nothing for it, so it reads on behind them.
    "A \"\" -->|x",
    "A \"``\"--> B",
    "A call ()--> B",
    "A --> call ()B",
    "A accDescr {}--> B",
    "A --> accDescr {}B",
    "1accDescr{} --> B",
    "title accDescr {}",
    "click \"\" A -- x",
    "classDef hot click \"\"",
    "click A\"x y\" f",
    // What is in the brackets goes to the first `)`.
    "click A call f \"(\"",
    "click A call f(\") \")",
    // The `;` can belong to a color here too.
    "A[style:#35;x] --> B;C",
    "class A mystyle:#1,y;C",
    // The quotes in a tag are others for Mermaid.
    "A[<a b=\"] --- B[\">]",
    "A -- \"<a b=\" --- B -- \">\" --> C",
    "A -- \"<b style=\"color:red;\">x</b>\" --> B",
    "click A \"<a b=\"; B; C\">\"",
    // Some of its rules see a space or the end of a line.
    "A \u{feff}--> B",
    "A -->|a\u{2028}%% b| c",
];

#[test]
fn what_a_line_leaves_open() {
    for &line in OPEN {
        for code in [
            format!("graph TD\n{line}\nB"),
            format!("graph TD\nC\n\n{line}"),
        ] {
            let number = code.lines().position(|own| own == line);
            let number = number.expect("the line is there") as u32 + 1;
            assert_eq!(read(&code, &LIMITS), Err(Unread::Open(number)), "{code}");
        }
        let code = format!("graph TD; {line}");
        assert_eq!(read(&code, &LIMITS), Err(Unread::Open(1)), "{code}");
    }
}

/// Lines that are whole, or that Mermaid refuses.
const WHOLE: &[&str] = &[
    "A>flag] --> B",
    "A[\"a [b\"]",
    "A[(db)]",
    "A[/slanted/]",
    "A[/loose]",
    "A -->|one<br>two| B",
    "A --- B",
    "A[it's]",
    "A[\"say \\\"hi\\\"\"]",
    "A[\"C:\\\\\"] --> B",
    "A[\"`a `b` c`\"]",
    "A@{ label: \"`x\" }",
    "A -- it's --> B",
    "A -- a; b --> B; C",
    "accDescr: The flow -- from A to B",
    "accDescr: 5\" wide",
    "accDescr: A flow;",
    "accDescr { a; \"b }",
    "accTitle: -->",
    "%% note [x",
    "%%{init: {\"a\": \"b\"}}%%",
    "direction LR",
    "direction LR;",
    "accDescr: The direction LR of it",
    "click A \"direction LR\"",
    "A[Which direction?]",
    "A[directionLR]",
    "A[x].-> B",
    "subgraph Step #35;1",
    "title A | B",
    "click A href \"u\"",
    "click A call f()",
    "click A f",
    "style A fill:#fff;",
    "A --> B %% note [x",
    "A --> B; %% note [x",
    "x --> B",
    "A -> B",
    "A --> direction",
    "title A --> B",
    "A .-> B",
    "v1.2-b",
    "A.b --> C",
    "end",
    "end %% note",
    "endpoint --> B",
    "subgraph Backend",
    "subgraph back-end",
    "subgraph \"Front end\"",
    "subgraph s [Click me at the end]",
    "call --> B",
    "A \"x\" B",
    "A calling B",
    "click A call f(\"a\", \"b\")",
    "click A \"u\" \"The end\"",
    "A --> B; style A fill:#f9f;",
    "A[\"<img src=\"a.png\" width=\"20\">\"]",
    "A[\"<b style=\"color:red;\">x</b>\"] --> B; C",
    "A -->|<b style=\"color:red;\">x</b>| B",
    "A[<a href=\"u?q=\">x</a>] --> B",
    // No tag, so its quotes stay.
    "A[\"a=\"] --> B[\"b=\"]",
    "A[x < y] -->|\"n=\"| B",
    "click A \"https://example.com/?q=\" _blank",
    "accDescr: The state=\"(on)\"",
];

#[test]
fn what_a_line_does_not_leave_open() {
    for &line in WHOLE {
        // One text over a `;` is cut in two by the engine.
        let is_cut = line.starts_with("A -- a;");
        let read = read(&format!("graph TD\n{line}\n"), &LIMITS);
        assert_eq!(matches!(read, Err(Unread::Open(2))), is_cut, "{line}");
        assert!(is_cut || read.is_ok(), "{line}: {read:?}");
    }
    assert_eq!(chart("---\na: --> [\n---\ngraph TD\nA").boxes().len(), 1);
}

/// Such a tag can begin in a line before, also in a comment.
#[test]
fn the_quotes_in_a_tag_over_two_lines_are_open() {
    for before in ["C[x <b]", "%% x <b", "C[x <b]\n\nD"] {
        let code = format!("graph TD\n{before}\nA[\"a=\"] --- B[\"b\"]");
        let number = code.lines().count() as u32;
        assert_eq!(read(&code, &LIMITS), Err(Unread::Open(number)), "{code}");
        let code = code.replace("<b", "<b>");
        assert!(read(&code, &LIMITS).is_ok(), "{code}");
    }
}

#[test]
fn a_direction_over_two_lines_is_open() {
    for next in ["LR --> B", "\n  TBD[x]"] {
        let code = format!("graph TD\nA --> direction\n{next}");
        assert_eq!(read(&code, &LIMITS), Err(Unread::Open(2)), "{code}");
    }
    for line in [
        "accTitle --> direction",
        "accTitle = direction",
        "direction LR-direction",
    ] {
        let code = format!("graph TD\n{line}\nLR --> B");
        assert_eq!(read(&code, &LIMITS), Err(Unread::Open(2)), "{code}");
    }
    let header = "graph TD; A --> direction\nLR --> B";
    assert_eq!(read(header, &LIMITS), Err(Unread::Open(1)));
    assert_eq!(
        chart("graph TD\nA --> direction\nB --> LR").boxes().len(),
        4
    );
}

/// Mermaid looks for a directive everywhere, and the engine at the start of a line.
#[test]
fn a_directive_that_hides_lines_from_mermaid_alone_is_open() {
    for (code, number) in [
        ("graph TD\n%% %%{init: {}\nA", 2),
        ("graph TD\nA\n%%{init: {}}%% %%{wrap\nB\n}%%\nC", 3),
        ("graph TD\naccTitle: a %%{wrap\nB", 2),
        ("graph TD\nA --- %%{init: {}}%%\nB", 2),
    ] {
        assert_eq!(read(code, &LIMITS), Err(Unread::Open(number)), "{code}");
    }
    for code in [
        "graph TD\n%% %%{init: {}}%%\nA",
        "graph TD\n%% %%{init: {\n%% a: 1\n%% }}%%\nA",
        "graph TD\nA\n%% %%{init: {",
    ] {
        assert_eq!(chart(code).boxes().len(), 1, "{code}");
    }
}

/// Mermaid takes a directive out by its name, and stops behind a second word.
#[test]
fn a_directive_that_mermaid_reads_as_boxes_is_open() {
    for directive in [
        "%%{\"x\"}\nA --> B\n%%}%%",
        "%%{}}%%",
        "%%{wrap a A[\"}%%",
        "%%{init: a accDescr{ b }%%",
        // A comment for the engine.
        "%%%{wrap}%% --> B",
        "%%%%{wrap}%%{x}",
        "%%{wrap}%% %%{wrap}%% A --> B",
    ] {
        let code = format!("graph TD\n{directive}\nC");
        assert_eq!(read(&code, &LIMITS), Err(Unread::Open(2)), "{code}");
    }
    for directive in [
        "%%{wrap}%%",
        "%%{ init : { 'theme': 'dark' } }%%",
        "%%{\n  init: {\n    'theme': 'dark'\n  }\n}%%",
        "%%{wrap: true }%%",
        "%%{init: 'a b'}%%",
        "%%{wrap}%% %%{init: {}}%%",
        "%%% %%{wrap}%% --> B",
    ] {
        let code = format!("{directive}\ngraph TD\nC");
        assert_eq!(chart(&code).boxes().len(), 1, "{code}");
    }
}

/// The rest of the header's line is no comment for Mermaid.
#[test]
fn a_comment_behind_the_header_can_be_open() {
    for code in ["graph TD;%% -->\nB", "graph TD; %%-.-> C\nB"] {
        assert_eq!(read(code, &LIMITS), Err(Unread::Open(1)), "{code}");
    }
    assert_eq!(chart("graph TD; %% a note\nB").boxes().len(), 1);
}

/// All behind it is skipped, so the chart is neither empty nor what is before it.
#[test]
fn what_has_no_end_before_the_chart_is_open() {
    for (code, number) in [
        ("%%{init: {'theme': 'dark'}}\ngraph TD\nA", 1),
        ("%% a\n%%{init: {\n}}%\ngraph TD\nA", 2),
        ("graph TD\nA --> B\n%%{ later\nC --> D", 3),
        ("\n---\ntitle: a\ngraph TD\nA", 2),
    ] {
        assert_eq!(read(code, &LIMITS), Err(Unread::Open(number)), "{code}");
    }
    assert_eq!(read("pie\n%%{ later", &LIMITS), Err(Unread::Other));
}
