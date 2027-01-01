mod limits;
mod open;
mod ranges;

use super::label::{Site, shown};
use super::statement::{Kind, Statement};
use super::*;
use crate::{Block, parse};

/// Those of the app.
const LIMITS: Limits = Limits {
    bytes: 32 * 1024,
    line: 1_000,
    items: 400,
    depth: 8,
};

#[track_caller]
fn chart(code: &str) -> Chart {
    read(code, &LIMITS).unwrap_or_else(|unread| panic!("{unread:?}: {code:?}"))
}

fn slice(code: &str, range: ByteRange) -> &str {
    &code[range.start as usize..range.end as usize]
}

/// `name|text|shape|its place in the code`, and the subgraph.
fn box_line(code: &str, chart: &Chart, number: u32) -> String {
    let own = &chart.boxes()[number as usize];
    let place = slice(code, chart.place(ChartPart::Box(number)));
    let shape = &own.shape;
    let subgraph = own.subgraph.map_or(String::new(), |s| format!("|in {s}"));
    format!("{}|{}|{shape:?}|{place}{subgraph}", own.name, own.text)
}

fn name(chart: &Chart, end: End) -> &str {
    match end {
        End::Box(number) => &chart.boxes()[number as usize].name,
        End::Subgraph(number) => {
            let name = chart.subgraphs()[number as usize].name.as_deref();
            name.expect("an arrow goes to a name")
        }
    }
}

/// `from kind to|text|its place in the code`, with `*2` for one that is two ranks long.
fn arrow_line(code: &str, chart: &Chart, number: u32) -> String {
    let own = &chart.arrows()[number as usize];
    let head = |head, arrow| match head {
        Head::None => "",
        Head::Arrow => arrow,
        Head::Round => "o",
        Head::Cross => "x",
    };
    let line = match own.kind.line {
        Line::Solid => "--",
        Line::Dotted => "-.-",
        Line::Thick => "==",
        Line::Unseen => "~~~",
    };
    let kind = [head(own.kind.start, "<"), line, head(own.kind.end, ">")].concat();
    let Kind::Chain { links, .. } = &chart.statements[own.link.statement as usize].kind else {
        panic!("an arrow is in a chain");
    };
    let length = match links[own.link.link as usize].length {
        1 => String::new(),
        length => format!("*{length}"),
    };
    let place = slice(code, chart.place(ChartPart::Arrow(number)));
    let subgraph = |end| {
        matches!(end, End::Subgraph(_))
            .then_some("#")
            .unwrap_or_default()
    };
    format!(
        "{}{} {kind}{length} {}{}|{}|{place}",
        subgraph(own.from),
        name(chart, own.from),
        subgraph(own.to),
        name(chart, own.to),
        own.text.as_deref().unwrap_or("-"),
    )
}

/// All boxes, then all arrows.
fn parts_of(code: &str) -> Vec<String> {
    let chart = chart(code);
    let boxes = (0..chart.boxes().len() as u32).map(|number| box_line(code, &chart, number));
    let arrows = (0..chart.arrows().len() as u32).map(|number| arrow_line(code, &chart, number));
    boxes.chain(arrows).collect()
}

#[track_caller]
fn check(lines: &str, parts: &[&str]) {
    assert_eq!(parts_of(&format!("graph TD\n{lines}")), parts, "{lines}");
}

#[test]
fn a_box_of_each_shape_is_read() {
    for (text, part) in [
        ("A", "A|A|Rectangle|A"),
        ("A[One]", "A|One|Rectangle|One"),
        ("A( One )", "A|One|Rounded|One"),
        ("A([One])", "A|One|Pill|One"),
        ("A[[One]]", "A|One|Subroutine|One"),
        ("A[(One)]", "A|One|Cylinder|One"),
        ("A((One))", "A|One|Circle|One"),
        ("A(((One)))", "A|One|DoubleCircle|One"),
        ("A>One]", "A|One|Flag|One"),
        ("A{One}", "A|One|Diamond|One"),
        ("A{{One}}", "A|One|Hexagon|One"),
        ("A[/One/]", "A|One|Slanted|One"),
        ("A[\\One\\]", "A|One|SlantedBack|One"),
        ("A[/One\\]", "A|One|Trapezoid|One"),
        ("A[\\One/]", "A|One|TrapezoidOnTop|One"),
        ("A[/One]", "A|/One|Loose|/One"),
        ("A[/]", "A|/|Loose|/"),
        ("A[\"One\" two]", "A|\"One\" two|Loose|\"One\" two"),
        ("A[]", "A||Rectangle|"),
        ("A[\" \"]", "A||Rectangle|\" \""),
        ("A[items[0]]", "A|items[0]|Rectangle|items[0]"),
        ("A[ \"a [b\" ]", "A|a [b|Rectangle|\"a [b\""),
        ("A@{ shape: Docs }", "A|A|Named(\"docs\")|A"),
        (
            "A@{ shape: \"docs\", label: \"a, b\" }",
            "A|a, b|Named(\"docs\")|\"a, b\"",
        ),
        ("A@{ icon: \"fa:x\" }", "A|A|Named(\"\")|A"),
        (
            "web-server_1:::hot",
            "web-server_1|web-server_1|Rectangle|web-server_1",
        ),
        ("École[One]:::hot", "École|One|Rectangle|One"),
        ("A[One]\nA[Two]\nA", "A|Two|Rectangle|Two"),
        ("A[One]\nA@{ shape: docs }", "A|One|Named(\"docs\")|One"),
        ("A[One]; A(( )); %% A[Two]", "A||Circle|"),
        ("A[x;y];;", "A|x;y|Rectangle|x;y"),
        ("end1", "end1|end1|Rectangle|end1"),
    ] {
        check(text, &[part]);
    }
}

#[test]
fn a_link_of_each_kind_is_read() {
    for (link, arrow) in [
        ("-->", "A --> B|-|-->"),
        ("---", "A -- B|-|---"),
        ("---->", "A -->*3 B|-|---->"),
        ("-.->", "A -.-> B|-|-.->"),
        ("-.-", "A -.- B|-|-.-"),
        ("-..->", "A -.->*2 B|-|-..->"),
        ("==>", "A ==> B|-|==>"),
        ("===", "A == B|-|==="),
        ("~~~", "A ~~~ B|-|~~~"),
        ("<-->", "A <--> B|-|<-->"),
        ("o--o", "A o--o B|-|o--o"),
        ("x==x", "A x==x B|-|x==x"),
        ("--x", "A --x B|-|--x"),
        ("-->|yes|", "A --> B|yes|yes"),
        ("--> | \"a | b\" | ", "A --> B|a | b|\"a | b\""),
        ("-->||", "A --> B|-|-->"),
        ("-- yes -->", "A --> B|yes|yes"),
        ("-- yes ---", "A -- B|yes|yes"),
        ("<-- yes --->", "A <-->*2 B|yes|yes"),
        ("== a=b ==>", "A ==> B|a=b|a=b"),
        ("-. v1.2 .->", "A -.-> B|v1.2|v1.2"),
        ("-- \"x --> y\" -->", "A --> B|x --> y|\"x --> y\""),
        ("-- a -->|b|", "A --> B|b|b"),
        ("e1@-->", "A --> B|-|-->"),
        ("e1@-- yes -->", "A --> B|yes|yes"),
    ] {
        let boxes = ["A|A|Rectangle|A", "B|B|Rectangle|B"];
        check(&format!("A {link} B"), &[&boxes[..], &[arrow]].concat());
    }
    check(
        "A--oB--o C",
        &["A|A|Rectangle|A", "C|C|Rectangle|C", "A --o C|oB|oB"],
    );
}

#[test]
fn arrows_come_in_the_order_of_the_code() {
    let boxes = ["A", "B", "C", "D"].map(|name| format!("{name}|{name}|Rectangle|{name}"));
    let boxes = boxes.each_ref().map(String::as_str);
    let check_all = |code: &str, arrows: &[&str]| check(code, &[&boxes[..], arrows].concat());
    check_all(
        "A & B --> C&D",
        &[
            "A --> C|-|-->",
            "A --> D|-|-->",
            "B --> C|-|-->",
            "B --> D|-|-->",
        ],
    );
    check_all(
        "A --> B --> C; C -->|x| D\nA --> B",
        &[
            "A --> B|-|-->",
            "B --> C|-|-->",
            "C --> D|x|x",
            "A --> B|-|-->",
        ],
    );
}

#[test]
fn subgraphs_have_their_boxes_and_arrows() {
    check(
        "A --> B\nsubgraph s [\"The title\"]\nB --> C\nsubgraph t\nD\nend\nend\nE",
        &[
            "A|A|Rectangle|A",
            "B|B|Rectangle|B|in 0",
            "C|C|Rectangle|C|in 0",
            "D|D|Rectangle|D|in 1",
            "E|E|Rectangle|E",
            "A --> B|-|-->",
            "B --> C|-|-->",
        ],
    );
    let inner = ["B|B|Rectangle|B|in 0", "A|A|Rectangle|A"];
    check(
        "subgraph s\nB\nend\nA --> s",
        &[&inner[..], &["A --> #s|-|-->"]].concat(),
    );
    check(
        "A --> s\nsubgraph s[T]\nB\nend\ns --> s",
        &[
            "A|A|Rectangle|A",
            "B|B|Rectangle|B|in 0",
            "A --> #s|-|-->",
            "#s --> #s|-|-->",
        ],
    );
    // A subgraph without a box, and a box of its own with that name.
    check(
        "A --> s\nsubgraph s\nend",
        &["A|A|Rectangle|A", "s|s|Rectangle|s", "A --> s|-|-->"],
    );
    check(
        "A --> s[One]\nsubgraph s\nB\nend",
        &[
            "A|A|Rectangle|A",
            "s|One|Rectangle|One",
            "B|B|Rectangle|B|in 0",
            "A --> s|-|-->",
        ],
    );
    // Two that have only each other.
    check(
        "subgraph s\nt\nend\nsubgraph t\ns\nend",
        &["t|t|Rectangle|t|in 0", "s|s|Rectangle|s|in 1"],
    );
    let titles = chart("graph\nsubgraph a b\nsubgraph \"c\"\nend\nend\nsubgraph\nsubgraph d");
    let own = titles.subgraphs().iter();
    let own: Vec<_> = own.map(|own| (own.name.as_deref(), own.parent)).collect();
    assert_eq!(
        own,
        [
            (None, None),
            (None, Some(0)),
            (None, None),
            (Some("d"), Some(2))
        ]
    );
}

/// Statements that are no chain, by what they name.
#[test]
fn settings_are_read() {
    let code = "graph TD\nclass A,B hot\nclick B,C \"u;v\";style A fill:#333;\nlinkStyle 0,12,default x\n\
                A e1@--> B\ne1@{ animate: true }\nclassDef hot fill:#f96;\naccTitle: a --> [b\ndirection BT";
    let chart = chart(code);
    let of_one = |statement: &Statement| match &statement.kind {
        Kind::Names(names) => {
            let names = names.iter().map(|&name| slice(code, name));
            names.collect::<Vec<_>>().join("+")
        }
        Kind::LinkStyle(numbers) => {
            let numbers = numbers.iter().map(|(range, number)| {
                assert_eq!(slice(code, *range), number.to_string());
                number.to_string()
            });
            numbers.collect::<Vec<_>>().join("+")
        }
        Kind::LinkSettings(name) => format!("@{}", slice(code, *name)),
        Kind::Direction(word, _) => slice(code, *word).to_owned(),
        Kind::Chain { .. } => "chain".to_owned(),
        Kind::Other => "other".to_owned(),
        Kind::Subgraph { .. } | Kind::End | Kind::Unknown => "wrong".to_owned(),
    };
    let found: Vec<_> = chart.statements.iter().map(of_one).collect();
    let wanted = [
        "A+B", "B+C", "A", "0+12", "chain", "@e1", "other", "other", "BT",
    ];
    assert_eq!(found, wanted);
    assert_eq!(chart.unknown_lines(), []);
}

#[test]
fn the_direction_is_that_of_the_engine() {
    for (code, direction) in [
        ("graph", Direction::Down),
        ("graph TD;", Direction::Down),
        ("flowchart BT", Direction::Up),
        ("graph LR; A --> B", Direction::Right),
        ("graph TD\ndirection RL\nA", Direction::Left),
        (
            "graph TD\ndirection RL\ndirection LR\nA --> B",
            Direction::Right,
        ),
        ("graph TD\nA --> B\ndirection RL", Direction::Down),
        ("graph TD\nsubgraph s\ndirection RL\nend", Direction::Down),
    ] {
        assert_eq!(chart(code).direction(), direction, "{code:?}");
        assert_eq!(chart(code).unknown_lines(), [], "{code:?}");
    }
}

#[test]
fn a_subgraph_can_have_a_direction_of_its_own() {
    use Direction::{Down, Left, Right, Up};
    for (code, scopes) in [
        ("graph TD\nsubgraph s\nA\nend", vec![(None, Down)]),
        (
            "graph TD\nsubgraph s\ndirection LR\nA --> B\nend",
            vec![(Some(0), Right)],
        ),
        // The last one counts, also behind an arrow.
        (
            "graph TD\nsubgraph s\ndirection LR\nA --> B\ndirection RL\nend",
            vec![(Some(0), Left)],
        ),
        (
            "graph LR\nsubgraph s\ndirection LR\nA\nend",
            vec![(Some(0), Right)],
        ),
        // An arrow out of it, and into it.
        (
            "graph TD\nsubgraph s\ndirection LR\nA --> B\nend\nB --> C",
            vec![(None, Down)],
        ),
        (
            "graph TD\nsubgraph s\ndirection LR\nA --> B\nend\nC --> A",
            vec![(None, Down)],
        ),
        // One to the subgraph itself.
        (
            "graph TD\nsubgraph s\ndirection LR\nA --> B\nend\nC --> s",
            vec![(Some(0), Right)],
        ),
        // One from inside it to the subgraph itself ends at a box in it.
        (
            "graph TD\nsubgraph s\ndirection LR\nA --> B --> s\nend",
            vec![(Some(0), Right)],
        ),
        (
            "graph TD\nsubgraph s\ndirection LR\nA\ns --> A\ns --> s\nend",
            vec![(Some(0), Right)],
        ),
        // The first box of the outer one is in the inner one, or not.
        (
            "graph TD\nsubgraph o\nsubgraph s\ndirection LR\nA --> B --> o\nend\nC\nend",
            vec![(None, Down), (Some(1), Right)],
        ),
        (
            "graph TD\nsubgraph o\nC\nsubgraph s\ndirection LR\nA --> B --> o\nend\nend",
            vec![(None, Down), (None, Down)],
        ),
        // The inner one without a direction goes as the outer one.
        (
            "graph TD\nsubgraph s\ndirection LR\nsubgraph t\nA\nend\nend",
            vec![(Some(0), Right), (Some(0), Right)],
        ),
        // An arrow from the one to the other leaves both, but not the one around them.
        (
            "graph LR\nsubgraph o\ndirection TB\nsubgraph s\ndirection RL\nA\nend\n\
             subgraph t\ndirection BT\nB\nend\nA --> B\nend",
            vec![(Some(0), Down), (Some(0), Down), (Some(0), Down)],
        ),
        (
            "graph LR\nsubgraph o\ndirection TB\nsubgraph s\ndirection RL\nA\nend\n\
             subgraph t\ndirection BT\nB\nend\ns --> t\nend",
            vec![(Some(0), Down), (Some(1), Left), (Some(2), Up)],
        ),
    ] {
        assert_eq!(chart(code).scopes(), scopes, "{code:?}");
    }
}

#[test]
fn what_stands_before_the_header_is_left_out() {
    let code = "---\ntitle: a [b\n---\n%%{init: {\n\"a\": 1}}%%\n\n  %% note [x\ngraph LR\nA";
    assert_eq!(parts_of(code), ["A|A|Rectangle|A"]);
    assert_eq!(chart(code).header.keyword, ByteRange::new(56, 61));
    for code in [
        "",
        "\n \r\n",
        "%% a",
        "---\na: b\n---\n",
        "%%{init: {}}%%\n",
    ] {
        assert_eq!(read(code, &LIMITS), Err(Unread::Empty), "{code:?}");
    }
    for code in ["pie\n\"a\": 1", "graphs TD", "sequenceDiagram", "A[\"x"] {
        assert_eq!(read(code, &LIMITS), Err(Unread::Other), "{code:?}");
    }
}

#[test]
fn a_text_shows_its_signs() {
    for (source, text) in [
        ("One", "One"),
        (" \" One \" ", "One"),
        ("one<br>two<BR/>three<br />four", "one\ntwo\nthree\nfour"),
        ("a\\nb", "a\nb"),
        ("\"a \\n b\"", "a\nb"),
        ("say #quot;hi#quot;", "say \"hi\""),
        (
            "#35;quot; &amp;lt; #59; &lt;&gt; &apos;#apos;",
            "#quot; &lt; ; <> ''",
        ),
        ("#gt; &nbsp; #8203;", "#gt; &nbsp; #8203;"),
        ("\"`**a**`\"", "**a**"),
        ("`a` b `c`", "`a` b `c`"),
        // Each way to write a `\`.
        ("C:#92;new", "C:\\new"),
        ("C:#92;#8203;new", "C:\\new"),
        ("C:\\dir", "C:\\dir"),
        ("\"C:\\temp\"", "C:\\temp"),
        ("\"a\\\\b\"", "a\\\\b"),
        ("\"C:\\\\new\"", "C:\\\new"),
        ("\"a\\\\\"", "a\\\\"),
        ("\"say \\\"hi\\\"\"", "say \"hi\""),
        ("\"a\\\\\\\"b\"", "a\\\\\"b"),
        ("a\\\"b\\\"", "a\\\"b\\\""),
        ("#35;92;", "#92;"),
        ("\"", "\""),
        ("", ""),
    ] {
        assert_eq!(shown(source, Site::Marks), text, "{source}");
    }
}

/// In a text with a formula, `\n` is the start of a word of TeX for Mermaid, outside of the `$$` too.
#[test]
fn a_formula_has_no_line_break() {
    for (source, marks, settings) in [
        // YAML keeps a `\` outside of quotes.
        ("$$x \\neq y$$", "$$x \\neq y$$", "$$x \\neq y$$"),
        ("\"$$x \\neq y$$\"", "$$x \\neq y$$", "$$x\neq y$$"),
        ("\"$$x \\\\neq y$$\"", "$$x \\\\neq y$$", "$$x \\\\neq y$$"),
        ("\"a\\nb $$x$$\"", "a\\nb $$x$$", "a\nb $$x$$"),
        ("\"`$$\\neq$$`\"", "$$\\neq$$", "$$\neq$$"),
        ("\"a<br>$$\\neq$$\"", "a\n$$\\neq$$", "a\n$$\neq$$"),
        ("\"$$$$\\n\"", "$$$$\\n", "$$$$"),
        // These have no formula.
        ("\"$$ C:\\new\"", "$$ C:\new", "$$ C:\new"),
        ("\"$$$\\neq$\"", "$$$\neq$", "$$$\neq$"),
        ("\"a\\\\nb\"", "a\\\nb", "a\\\nb"),
    ] {
        assert_eq!(shown(source, Site::Marks), marks, "{source}");
        assert_eq!(shown(source, Site::Settings), settings, "{source}");
    }
    check(
        "A@{ shape: docs, label: \"$$\\\\neq$$\" } -->|$$\\neq$$| B[$$\\neq$$]",
        &[
            "A|$$\\\\neq$$|Named(\"docs\")|\"$$\\\\neq$$\"",
            "B|$$\\neq$$|Rectangle|$$\\neq$$",
            "A --> B|$$\\neq$$|$$\\neq$$",
        ],
    );
}

#[test]
fn the_sign_of_a_backslash_ends_no_statement() {
    check(
        "A -- C:#92;new --> B",
        &[
            "A|A|Rectangle|A",
            "B|B|Rectangle|B",
            "A --> B|C:\\new|C:#92;new",
        ],
    );
    let code = "graph TD; A -- a#92;#8203; --> B; C";
    let boxes = ["A|A|Rectangle|A", "B|B|Rectangle|B", "C|C|Rectangle|C"];
    assert_eq!(
        parts_of(code),
        [&boxes[..], &["A --> B|a\\|a#92;#8203;"]].concat()
    );
}

#[test]
fn lines_that_are_not_understood_are_told() {
    let code = "graph TD\r\nA.b --> C\r\nend; A - B\rA --> B\n\nA -- --> B; A -> B; A @--> B\ndirection up";
    let chart = chart(code);
    assert_eq!(chart.unknown_lines(), [2, 3, 6, 7]);
    let own = chart
        .statements
        .iter()
        .filter(|own| own.kind == Kind::Unknown);
    let own: Vec<_> = own.map(|own| slice(code, own.range)).collect();
    let wanted = [
        "A.b --> C",
        "end",
        "A - B",
        "A -- --> B",
        "A -> B",
        "A @--> B",
        "direction up",
    ];
    assert_eq!(own, wanted);
    assert_eq!(self::chart("graph up\nA").unknown_lines(), [1]);
    let behind_settings = "graph TD\nA e1@--> B\ne1@{ animate: true } --> C";
    assert_eq!(self::chart(behind_settings).unknown_lines(), [3]);
}

#[test]
fn parts_are_what_tab_goes_through() {
    let chart = chart(
        "graph TD\nA --> B\nA ~~~ B\nA ~~~|x| B\nC@{ shape: Start }\nD@{ icon: \"fa:x\" }\n\
         subgraph s\nend\ns --> A",
    );
    let parts: Vec<_> = chart.parts().collect();
    let boxes = (0..5).map(ChartPart::Box);
    let arrows = [0, 2, 3].map(ChartPart::Arrow);
    assert_eq!(parts, boxes.chain(arrows).collect::<Vec<_>>());
    let with_text = parts.iter().map(|&part| chart.takes_text(part));
    let wanted = [true, true, false, true, false, true, true, true];
    assert_eq!(with_text.collect::<Vec<_>>(), wanted);
    let with_shape = (0..5).map(|number| chart.takes_shape(number));
    assert_eq!(
        with_shape.collect::<Vec<_>>(),
        [true, true, true, false, false]
    );
    // Numbers of an older chart.
    assert!(!chart.takes_text(ChartPart::Box(5)) && !chart.takes_shape(5));
    assert!(!chart.takes_text(ChartPart::Arrow(4)));
    assert!(chart.place(ChartPart::Arrow(4)).is_empty());
}

#[test]
fn usual_charts() {
    let text = include_str!("../../../../tests/fixtures/markdown/flowcharts.md");
    let blocks = parse(text);
    let codes: Vec<_> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::CodeBlock { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(codes.len(), 43);
    let mut others = Vec::new();
    for (number, code) in codes.iter().enumerate() {
        match read(code, &LIMITS) {
            Ok(chart) if chart.unknown_lines().is_empty() => {
                assert!(!chart.boxes().is_empty(), "{code}");
            }
            Ok(chart) => others.push((number, Ok(chart.unknown_lines().to_vec()))),
            Err(unread) => others.push((number, Err(unread))),
        }
    }
    let wanted = [
        (17, Err(Unread::Open(4))),
        (39, Ok(vec![2])),
        (41, Ok(vec![2, 3])),
    ];
    assert_eq!(others, wanted);
}
