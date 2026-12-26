//! Random documents: blocks of every kind, nested in quotes and items or directly beside each other.
//!
//! All random tests of documents use these, so what one of them needs is there for the others too. A new kind of block
//! gets a [`Kind`] with its forms, and a new way to write an old one is one more form.
//!
//! `PROPTEST_CASES=20000` runs that many cases of each test in `proptest!`, and `PROPTEST_RNG_SEED=1` always the same
//! ones. A document that shows a fault becomes a fixed test, since a seed gives another one once this file changes.

use std::ops::Range;

use nagira_core::ByteRange;
use proptest::prelude::*;
use proptest::sample::{Index, select};

/// Inline text. A line break in it is followed by the prefix of the containers around it.
const TEXT: [&str; 23] = [
    "a",
    "é b",
    "*a*",
    "**b *c***",
    "~~d~~",
    "`code`",
    "`` a`b ``",
    "`a\nb`",
    "[a]",
    "[b *c*](x \"t\")",
    "![d](y)",
    "<b>",
    "<b\nc>",
    "\\*q*",
    "&amp;",
    "a  \nb",
    "a\\\nb",
    "=== z",
    "[ ]",
    "[x] a",
    "$x$",
    "$$*y*\nz$$",
    "$`v`$",
];

/// A kind of block.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Kind {
    Paragraph,
    Heading,
    /// A heading with a line below its text.
    Underlined,
    Rule,
    Definition,
    Fence,
    /// Code that goes on to the end of what it is in.
    OpenFence,
    /// A fence whose code is drawn: a diagram or a formula.
    Drawn,
    /// A formula between `$$` in a block of its own.
    Formula,
    Indented,
    Html,
    /// HTML that goes on to the end of what it is in.
    OpenHtml,
    Table,
    /// It is front matter only at the start of the document.
    FrontMatter,
    List,
    Quote,
}

impl Kind {
    pub const ALL: [Self; 16] = [
        Self::Paragraph,
        Self::Heading,
        Self::Underlined,
        Self::Rule,
        Self::Definition,
        Self::Fence,
        Self::OpenFence,
        Self::Drawn,
        Self::Formula,
        Self::Indented,
        Self::Html,
        Self::OpenHtml,
        Self::Table,
        Self::FrontMatter,
        Self::List,
        Self::Quote,
    ];

    /// The ways to write it.
    pub const fn forms(self) -> &'static [&'static str] {
        match self {
            Self::Paragraph => &["a", "*a* b\nc", "[x] a", "[ ]", "a $x$  \n`b`"],
            Self::Heading => &["# h *i*", "## a  ##", "#"],
            Self::Underlined => &["Title\n===", "a\nb\n---"],
            Self::Rule => &["***", "---", "_ _ _"],
            // Tests that leave out definitions look for `]: `.
            Self::Definition => &["[a]: x", "[b]: y\n[c]: z", "[d]: <x y>\n  't'"],
            Self::Fence => &[
                "```\ncode\n\n\tin\n```",
                "  ~~~ rs\n  a\n   b\n  ~~~",
                "~~~\na\n~~~ b\n~~~~",
                "```\n```",
            ],
            Self::OpenFence => &["```\nopen", "```\na\n```>", "~~~"],
            Self::Drawn => &[
                "```mermaid\ngraph LR\n  A[a] --> B\n```",
                "~~~ mermaid\nflowchart TD\n\nA --- B\n~~~",
                "```math\nx^2\n\n+ y\n```",
            ],
            Self::Formula => &["$$\nx\n$$", "$$x + 1$$"],
            Self::Indented => &["    code\n\n      more", "\tcode\n\t\tmore"],
            Self::Html => &[
                "<div>\n  *x*\n</div>",
                "<!-- a\n\nb -->",
                "<pre>\n\na</pre>",
                "<?a\n\n?>",
                "<!A b>",
                "<![CDATA[\n\n]]>",
                "<i>\nx",
            ],
            Self::OpenHtml => &["<!-- open", "<script>\n\nopen"],
            Self::Table => &[
                "| a | b |\n|---|---|\n| c | d |",
                "a | b\n:-|-:\nc\n\\| | `d` | e",
                "| a |\n|---|",
            ],
            Self::FrontMatter => &["---\nk: v\n---", "+++\nk = 1\n+++"],
            Self::List => &["- a\n- b", "1. a\n\n   b", "-"],
            Self::Quote => &["> a", ">", "> a\n>\n> b"],
        }
    }

    /// Any of its forms.
    pub fn any(self) -> impl Strategy<Value = String> {
        select(self.forms()).prop_map(str::to_owned)
    }
}

/// One of the `kinds`, and one of its forms.
fn one_of(kinds: &'static [Kind]) -> impl Strategy<Value = (Kind, &'static str)> {
    (select(kinds), any::<Index>()).prop_map(|(kind, form)| (kind, *form.get(kind.forms())))
}

/// What is around a block: what starts its first line, and all others.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Around {
    pub first: &'static str,
    pub rest: &'static str,
}

/// Nothing, a quote, an item, or one in the other.
pub const AROUND: [Around; 9] = [
    Around::of("", ""),
    Around::of("> ", "> "),
    Around::of(">", ">"),
    Around::of("- ", "  "),
    Around::of("12. ", "    "),
    Around::of("-\t", "\t"),
    Around::of("- [ ] ", "  "),
    Around::of("> - ", ">   "),
    Around::of("- > ", "  > "),
];

impl Around {
    const fn of(first: &'static str, rest: &'static str) -> Self {
        Self { first, rest }
    }
}

/// A block above or below another.
#[derive(Clone, Debug)]
pub struct Neighbour {
    pub kind: Kind,
    pub form: &'static str,
    /// Whether a blank line is between the two.
    pub is_apart: bool,
    /// Whether it is in the same quote or item.
    pub is_inside: bool,
}

/// A document in which other blocks are right above and below one.
#[derive(Clone, Debug)]
pub struct Beside {
    pub text: String,
    /// From the first character of the block to the end of its last line, without the line break. It can be something
    /// else than a block there: what is above can take it in.
    pub block: ByteRange,
    pub above: Neighbour,
    pub below: Neighbour,
    pub around: Around,
    pub ending: &'static str,
}

/// `block` with every kind of block above and below it, with and without a blank line between them, in quotes and items
/// and with every line ending. The block can be a [`Kind::any`] or a text of the test itself.
pub fn beside(block: impl Strategy<Value = String>) -> impl Strategy<Value = Beside> {
    let neighbour = || {
        let is_inside = prop::bool::weighted(0.7);
        (one_of(&Kind::ALL), any::<bool>(), is_inside).prop_map(
            |((kind, form), is_apart, is_inside)| Neighbour {
                kind,
                form,
                is_apart,
                is_inside,
            },
        )
    };
    let ending = select(&ENDINGS[..]);
    let around = select(&AROUND[..]);
    let parts = (
        block,
        neighbour(),
        neighbour(),
        around,
        ending,
        any::<bool>(),
    );
    parts.prop_map(|(block, above, below, around, ending, has_last_break)| {
        let mut page = Page::new(around, ending);
        page.put(above.form, above.is_inside);
        page.part(above.is_apart, above.is_inside);
        let block = page.put(&block, true);
        page.part(below.is_apart, below.is_inside);
        page.put(below.form, below.is_inside);
        if !has_last_break {
            page.text.truncate(page.text.len() - ending.len());
        }
        Beside {
            text: page.text,
            block,
            above,
            below,
            around,
            ending,
        }
    })
}

/// A document that is written from the top.
struct Page {
    text: String,
    around: Around,
    ending: &'static str,
    /// Whether the marker of the item around the block is there.
    is_marked: bool,
}

impl Page {
    fn new(around: Around, ending: &'static str) -> Self {
        Self {
            text: String::new(),
            around,
            ending,
            is_marked: false,
        }
    }

    /// Writes a block, and returns where it is.
    fn put(&mut self, block: &str, is_inside: bool) -> ByteRange {
        let mut start = None;
        let mut end = 0;
        for line in block.replace("\r\n", "\n").split(['\r', '\n']) {
            let prefix = match (is_inside, self.is_marked) {
                (false, _) => "",
                (true, false) => self.around.first,
                (true, true) => self.around.rest,
            };
            self.is_marked |= is_inside;
            self.text.push_str(if line.is_empty() {
                prefix.trim_end()
            } else {
                prefix
            });
            start.get_or_insert(self.text.len());
            self.text.push_str(line);
            end = self.text.len();
            self.text.push_str(self.ending);
        }
        ByteRange::new(start.unwrap_or(end) as u32, end as u32)
    }

    /// Writes a blank line if `is_apart` is set.
    fn part(&mut self, is_apart: bool, is_inside: bool) {
        if is_apart {
            // Before the marker of an item it is a line outside of it.
            self.put("", is_inside && self.is_marked);
        }
    }
}

pub const ENDINGS: [&str; 3] = ["\n", "\r\n", "\r"];

type Lines = Vec<String>;

fn lines(text: &str) -> Lines {
    text.split('\n').map(str::to_owned).collect()
}

fn paragraph() -> impl Strategy<Value = Lines> {
    let indent = select(vec!["", "", "", " ", "   ", "      "]);
    let word = (select(TEXT.to_vec()), select(vec![" ", " ", "\n", "  "]));
    (indent, prop::collection::vec(word, 1..5)).prop_map(|(indent, words)| {
        let text: String = words.iter().flat_map(|(word, gap)| [*word, *gap]).collect();
        let text = text.strip_suffix('\n').unwrap_or(&text);
        lines(text)
            .iter()
            .enumerate()
            .map(|(line, text)| match line {
                0 => text.clone(),
                _ => format!("{indent}{text}"),
            })
            .collect()
    })
}

fn quote(blocks: &[String], marker: &str, lazy: usize) -> Lines {
    blocks
        .iter()
        .enumerate()
        .map(|(line, text)| match line {
            _ if line > 0 && line == lazy => text.clone(),
            _ => format!("{marker}{text}"),
        })
        .collect()
}

fn item(blocks: &[String], marker: &str, gap: &str, lazy: usize, tabs: bool) -> Lines {
    // The columns up to the item's text, with tab stops of four.
    let width = match gap {
        "\t" => (marker.len() / 4 + 1) * 4,
        "\n" => marker.len() + 1,
        _ => marker.len() + gap.len(),
    };
    // A tab can be wider than the indent, and what is too much is an indent of the text.
    let indent = if tabs {
        "\t".repeat(width.div_ceil(4))
    } else {
        " ".repeat(width)
    };
    let mut out = Vec::new();
    if gap == "\n" {
        out.push(marker.to_owned());
    }
    for (line, text) in blocks.iter().enumerate() {
        out.push(match line {
            0 if gap != "\n" => format!("{marker}{gap}{text}"),
            _ if text.is_empty() || (line > 0 && line == lazy) => text.clone(),
            _ => format!("{indent}{text}"),
        });
    }
    out
}

/// The blocks in nested documents. The nesting makes the quotes and lists, and front matter is only at the start of one.
const LEAVES: [Kind; 13] = [
    Kind::Paragraph,
    Kind::Heading,
    Kind::Underlined,
    Kind::Rule,
    Kind::Definition,
    Kind::Fence,
    Kind::OpenFence,
    Kind::Drawn,
    Kind::Formula,
    Kind::Indented,
    Kind::Html,
    Kind::OpenHtml,
    Kind::Table,
];

/// Blocks nested in quotes and items, up to three deep, in any line ending. A line can be without the
/// markers and indent around it.
pub fn nested() -> impl Strategy<Value = String> {
    nested_with(0..20)
}

/// The same, with the line at a place in `lazy` of each quote and item without its marker or indent.
pub fn nested_with(lazy: Range<usize>) -> impl Strategy<Value = String> {
    // A test leaves out documents with what it knows to be odd, such as HTML. So each kind is as frequent as another,
    // however many forms it has.
    let leaf = prop_oneof![
        14 => paragraph(),
        13 => one_of(&LEAVES).prop_map(|(_, form)| lines(form)),
        1 => Just(vec![String::new()]),
    ];
    let blocks = leaf.prop_recursive(3, 24, 3, move |inner| {
        let blocks = prop::collection::vec((inner, any::<bool>()), 1..4).prop_map(|blocks| {
            let mut out = Vec::new();
            for (lines, blank) in blocks {
                out.extend(lines);
                out.extend(blank.then(String::new));
            }
            out
        });
        let quote_marker = select(vec!["> ", "> ", ">", " > ", ">\t"]);
        let item_marker = select(vec!["-", "*", "1.", "123.", " -", "   +"]);
        let gap = select(vec![" ", " ", "   ", "\t", "\n"]);
        prop_oneof![
            blocks.clone(),
            (blocks.clone(), quote_marker, lazy.clone())
                .prop_map(|(blocks, marker, lazy)| quote(&blocks, marker, lazy)),
            (
                blocks.clone(),
                item_marker,
                gap,
                lazy.clone(),
                prop::bool::weighted(0.2)
            )
                .prop_map(|(blocks, marker, gap, lazy, tabs)| item(
                    &blocks, marker, gap, lazy, tabs
                )),
        ]
    });
    let ending = select(&ENDINGS[..]);
    (blocks, ending, any::<bool>()).prop_map(|(lines, ending, last)| {
        let mut text = lines.join("\n");
        if last {
            text.push('\n');
        }
        text.replace('\n', ending)
    })
}
