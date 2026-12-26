//! Flowcharts for property tests: all that makes them hard to read, and charts with characters changed.

use proptest::prelude::*;
use proptest::sample::{Index, select};

const NAMES: [&str; 19] = [
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "web-server",
    "db_1",
    "x1",
    "o2",
    "n1",
    "n2",
    "Start",
    "École",
    "7",
    "end1",
    "node",
    "O",
    "s1",
];

const TEXTS: [&str; 42] = [
    "Start",
    "Two words",
    "a - b",
    "50% off",
    "a.b/c",
    "Is it?",
    "Größe",
    "日本語",
    "x = 1",
    "step 1: go",
    "a, b",
    "fa:fa-car Car",
    "one<br>two",
    "one<br/>two",
    "a\\nb",
    "#35;1",
    " Two blanks ",
    "#9829; &copy <b>b</b>",
    "A #amp; B",
    "say 'hi'",
    "x -> y",
    "a--b",
    "C:#92;new",
    "a#92;#8203;",
    "C:\\dir",
    "a\\.b\\",
    "$$x \\neq y$$ a\\nb",
    "\"$$x \\neq y$$ a\\nb\"",
    "$$ a\\nb",
    "",
    "\"Web (edge) server\"",
    "\"a #quot;b#quot; c\"",
    "\"x; y\"",
    "\"[a] {b} | c\"",
    "\"`**bold** text`\"",
    "\"-->\"",
    "\"%% no\"",
    "\"C:\\\\dir\"",
    "\"C:\\x (y)\\z\"",
    "\"say \\\"hi\\\"\"",
    "\" \"",
    "\"end\"",
];

const LINK_TEXTS: [&str; 14] = [
    "yes",
    "no",
    "two words",
    "50%",
    "v1.2",
    "\"a | b\"",
    "\"x (y)\"",
    "one<br>two",
    "\"#quot;q#quot;\"",
    "Größe",
    "C:#92;dir",
    "$$\\nu$$",
    "\"$$\\nu$$ a\\nb\"",
    "\"`md *x*`\"",
];

const BRACKETS: [(&str, &str); 16] = [
    ("[", "]"),
    ("[", "]"),
    ("[", "]"),
    ("(", ")"),
    ("{", "}"),
    ("([", "])"),
    ("[[", "]]"),
    ("[(", ")]"),
    ("((", "))"),
    ("(((", ")))"),
    (">", "]"),
    ("{{", "}}"),
    ("[/", "/]"),
    ("[\\", "\\]"),
    ("[/", "\\]"),
    ("[\\", "/]"),
];

const LINKS: [&str; 19] = [
    "-->", "-->", "-->", "---", "-.->", "==>", "---->", "-.-", "===", "<-->", "--o", "--x", "o--o",
    "x--x", "~~~", "-..->", "<-.->", "<==>", "-----",
];

const LINKS_WITH_TEXT: [(&str, &str); 8] = [
    ("--", "-->"),
    ("--", "---"),
    ("==", "==>"),
    ("-.", ".->"),
    ("--", "--->"),
    ("<--", "-->"),
    ("-.", ".-"),
    ("--", "--x"),
];

const SETTINGS: [&str; 18] = [
    "%% a comment --> [x",
    "",
    "style A fill:#f9f,stroke:#333",
    "style web-server,B stroke-dasharray: 5 5",
    "style B fill:none,stroke-width:0",
    "style A color:#00000000,stroke-width:0px",
    "class A,B hot",
    "classDef hot fill:#f96;",
    "click A \"https://example.com\" \"a tip\"",
    "click B href \"https://example.com\"",
    "linkStyle 0 stroke:#0f0,stroke-width:3px",
    "linkStyle 1,2 stroke:#f00;",
    "linkStyle default stroke:#888",
    "e1@{ animate: true }",
    "accTitle: a --> [b",
    "direction LR",
    "class e1 hot",
    "accDescr: 5\" wide",
];

/// Lines that are not understood, or leave something open.
const FAULTS: [&str; 18] = [
    "not a line at all",
    "A -- --> B",
    "A -->|open B",
    "A - B",
    "-->",
    "A -->",
    "{}",
    "end",
    "A.b --> C",
    "A[/x] --> B",
    "A[\"a\" b]",
    "A[one",
    "A[\"C:\\dir\\\"] --> B",
    "A -- x; y --> B",
    "accDescr {",
    "direction",
    "click A",
    "B@{ shape: docs",
];

/// Characters that mean something in a chart.
const SIGNS: [&str; 31] = [
    "\"", "[", "]", "(", ")", "{", "}", "-", ">", "|", "&", ";", "\\", "/", "@", ":", "#", "%",
    "\n", "\r", " ", "o", "x", ".", "=", "~", "<", "`", ",", "\u{a0}", "é",
];

/// Whether something that has this chance in a hundred is there.
fn chance(percent: u32) -> impl Strategy<Value = bool> {
    prop::bool::weighted(f64::from(percent) / 100.0)
}

fn some(percent: u32, text: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    (chance(percent), text).prop_map(|(is_there, text)| if is_there { text } else { String::new() })
}

fn a_box() -> impl Strategy<Value = String> {
    let brackets = (select(&BRACKETS[..]), select(&TEXTS[..])).prop_map(|((open, close), text)| {
        // The engine would end the statement at the `;`.
        let text = match open {
            ">" => text.replace("#amp;", "&amp;"),
            _ => text.to_owned(),
        };
        format!("{open}{text}{close}")
    });
    let named = (
        select(vec![
            "cyl", "docs", "hex", "start", "Rounded", "comment", "braces",
        ]),
        select(&TEXTS[..]),
    )
        .prop_map(|(shape, text)| {
            let text = text.replace(['"', '\\'], "");
            format!("@{{ shape: {shape}, label: \"{text}\" }}")
        });
    let bare = select(vec!["@{ shape: docs }", "@{ icon: \"fa:x\" }"]).prop_map(str::to_owned);
    let marks = prop_oneof![16 => brackets, 3 => named, 1 => bare];
    let class = select(vec![":::hot", ":::cold"]).prop_map(str::to_owned);
    (select(&NAMES[..]), some(45, marks), some(8, class))
        .prop_map(|(name, marks, class)| format!("{name}{marks}{class}"))
}

fn link() -> impl Strategy<Value = String> {
    let plain = (
        select(&LINKS[..]),
        some(
            35,
            select(&LINK_TEXTS[..]).prop_map(|text| format!("|{text}|")),
        ),
        select(vec![" ", " ", " ", ""]),
    )
        .prop_map(|(link, text, gap)| format!("{link}{gap}{text} "));
    let with_text = (select(&LINKS_WITH_TEXT[..]), select(&LINK_TEXTS[..]))
        .prop_map(|((open, close), text)| format!("{open} {text} {close} "));
    let name = select(vec!["e1@", "e2@"]).prop_map(str::to_owned);
    (some(6, name), prop_oneof![3 => plain, 1 => with_text])
        .prop_map(|(name, link)| format!(" {name}{link}"))
}

fn group() -> impl Strategy<Value = String> {
    let more = (select(vec![" & ", " & ", "&", "  &  "]), a_box());
    let more = more.prop_map(|(and, own)| format!("{and}{own}"));
    let more = prop_oneof![7 => Just(Vec::new()), 1 => prop::collection::vec(more, 1..3)];
    (a_box(), more).prop_map(|(first, more)| first + &more.concat())
}

fn chain() -> impl Strategy<Value = String> {
    let more = prop::collection::vec((link(), group()), 0..4);
    (group(), more).prop_map(|(first, more)| {
        let more = more.iter().map(|(link, group)| format!("{link}{group}"));
        first + &more.collect::<String>()
    })
}

/// A line of a chart, or the start or end of a subgraph.
#[derive(Clone, Debug)]
enum Line {
    Text(String),
    Subgraph(&'static str),
    End,
}

fn line(with_faults: bool) -> impl Strategy<Value = Line> {
    let title = select(vec!["", " [The title]", "[\"A (b)\"]"]);
    let fault = select(&FAULTS[..]).prop_map(|text| Line::Text(text.to_owned()));
    prop_oneof![
        20 => chain().prop_map(Line::Text),
        1 => (chain(), chain()).prop_map(|(a, b)| Line::Text(format!("{a};{b}"))),
        1 => chain().prop_map(|chain| Line::Text(format!("{chain};"))),
        9 => select(&SETTINGS[..]).prop_map(|text| Line::Text(text.to_owned())),
        3 => title.prop_map(Line::Subgraph),
        3 => Just(Line::End),
        u32::from(with_faults) => fault,
    ]
}

/// The lines with the names and the indents of their subgraphs.
fn nested(lines: Vec<Line>, indent: &str) -> Vec<String> {
    const DEEPEST: usize = 3;
    let mut out = Vec::new();
    let (mut depth, mut count) = (0, 0);
    let end = |depth: usize| format!("{}end", indent.repeat(depth));
    for line in lines {
        match line {
            Line::Text(text) if text.is_empty() => out.push(text),
            Line::Text(text) => out.push(format!("{}{text}", indent.repeat(depth + 1))),
            Line::Subgraph(title) if depth < DEEPEST => {
                depth += 1;
                count += 1;
                out.push(format!("{}subgraph s{count}{title}", indent.repeat(depth)));
            }
            Line::End if depth > 0 => {
                out.push(end(depth));
                depth -= 1;
            }
            Line::Subgraph(_) | Line::End => {}
        }
    }
    out.extend((1..=depth).rev().map(end));
    out
}

/// A flowchart. With faults, some have lines that are not understood or that leave something open.
pub fn charts(with_faults: bool) -> impl Strategy<Value = String> {
    let before = prop_oneof![
        8 => Just(""),
        1 => Just("---\ntitle: T\n---\n"),
        1 => Just("---\ntitle: ` ` ` `\n---\n"),
        1 => Just("%%{init: {'theme': 'dark'}}%%\n"),
    ];
    let header = select(vec![
        "flowchart TD",
        "flowchart LR",
        "graph TB",
        "graph BT;",
        "graph RL",
        "graph",
        "flowchart LR;",
    ]);
    let lines = prop::collection::vec(line(with_faults), 1..10);
    let indent = select(vec!["  ", "    ", "", "\t"]);
    let ending = select(vec!["\n", "\n", "\n", "\r\n", "\r"]);
    (before, header, lines, indent, ending, any::<bool>()).prop_map(
        |(before, header, lines, indent, ending, ends)| {
            let mut code = format!("{before}{header}\n{}", nested(lines, indent).join("\n"));
            if ends {
                code.push('\n');
            }
            code.replace('\n', ending)
        },
    )
}

/// A chart with a few characters taken out, doubled, swapped or put in.
pub fn changed_charts() -> impl Strategy<Value = String> {
    let change = (0..4, any::<Index>(), any::<Index>(), select(&SIGNS[..]));
    let changes = prop::collection::vec(change, 1..5);
    (charts(true), changes).prop_map(|(code, changes)| {
        let mut chars: Vec<char> = code.chars().collect();
        for (what, at, other, sign) in changes {
            if chars.is_empty() {
                break;
            }
            let (at, other) = (at.index(chars.len()), other.index(chars.len()));
            match what {
                0 => {
                    chars.remove(at);
                }
                1 => chars.insert(at, chars[at]),
                2 => chars.swap(at, other),
                _ => {
                    chars.splice(at..at, sign.chars());
                }
            }
        }
        chars.into_iter().collect()
    })
}
