//! Documents with code in quotes and items.

use proptest::prelude::*;

/// A quote or item around the code.
#[derive(Clone, Copy, Debug)]
pub enum Around {
    Quote { is_bare: bool },
    Item(&'static str),
}

impl Around {
    /// `lines` in it. Where `lacks` says so, a blank line is without the blanks before it, and where `is_further_in`
    /// does, a `>` has two spaces before it.
    fn put(
        self,
        lines: &[String],
        lacks: impl Fn(usize) -> bool,
        is_further_in: impl Fn(usize) -> bool,
    ) -> Vec<String> {
        let line = |(index, line): (usize, &String)| {
            let is_short = line.is_empty() && lacks(index);
            let before = if is_further_in(index) { "  " } else { "" };
            match self {
                Self::Quote { is_bare }
                    if is_short || is_bare && !line.starts_with([' ', '\t']) =>
                {
                    format!("{before}>{line}")
                }
                Self::Quote { .. } => format!("{before}> {line}"),
                Self::Item(marker) if index == 0 => format!("{marker}{line}"),
                Self::Item(_) if is_short => String::new(),
                Self::Item(marker) => " ".repeat(marker.len()) + line,
            }
        };
        lines.iter().enumerate().map(line).collect()
    }
}

/// Code in quotes and items, with or without a paragraph above it.
#[derive(Clone, Debug)]
pub struct Document {
    pub around: Vec<Around>,
    /// The lines of the code. The bits of a number say what is odd in the prefix of its line.
    pub code: Vec<(&'static str, u32)>,
    /// The marks of the fence. `None` for code by indent.
    pub fence: Option<&'static str>,
    indent: usize,
    /// From which line of the code on all have the whole indent of the fence.
    whole_from: usize,
    pub is_closed: bool,
    pub has_above: bool,
    /// An item above the outer quote, or nothing. A `>` with two spaces before it could be in that item.
    item_above: &'static [&'static str],
    /// What is right below code without an end, outside of the quotes and items.
    below: &'static [&'static str],
    ending: &'static str,
    has_end: bool,
}

impl Document {
    /// The number of the line that the code starts on.
    fn first(&self) -> usize {
        usize::from(self.fence.is_some()) + if self.has_above { 2 } else { 0 }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.has_above {
            lines.extend(["p".to_owned(), String::new()]);
        }
        let indent = " ".repeat(self.indent);
        lines.extend(self.fence.map(|marks| indent.clone() + marks));
        let is_behind_marker =
            !self.has_above && matches!(self.around.last(), Some(Around::Item(_)));
        lines.extend(self.code.iter().enumerate().map(|(index, (code, odd))| {
            // Fenced code can do without the indent of its fence, unless it has one of its own. Right behind a marker,
            // that indent is the gap of the marker.
            let is_whole = is_behind_marker || index >= self.whole_from;
            let own = if self.fence.is_none() || is_whole || code.starts_with([' ', '\t']) {
                self.indent
            } else {
                *odd as usize % (self.indent + 1)
            };
            " ".repeat(own) + code
        }));
        if self.is_closed {
            lines.extend(self.fence.map(|marks| indent.clone() + marks));
            let below = if is_behind_marker { &indent } else { "" };
            lines.extend([String::new(), below.to_owned() + "q"]);
        }
        let first = self.first();
        let odd = |line: usize| Some(self.code.get(line.checked_sub(first)?)?.1);
        for (level, around) in self.around.iter().rev().enumerate() {
            let lacks = |line: usize| odd(line).is_some_and(|odd| odd >> (level + 8) & 1 == 1);
            // The first line of the code can come right below the item (known issue 82).
            let is_further_in = |line: usize| {
                !self.item_above.is_empty()
                    && line > first
                    && odd(line).is_some_and(|odd| odd >> (level + 20) & 3 == 3)
            };
            lines = around.put(&lines, lacks, is_further_in);
        }
        for (index, line) in lines.iter_mut().enumerate() {
            // A tab has another width behind a `>` that is further in.
            if self.item_above.is_empty() && odd(index).is_some_and(|odd| odd >> 16 & 1 == 1) {
                *line = with_tabs(line);
            }
        }
        if !self.is_closed && !self.around.is_empty() {
            lines.extend(self.below.iter().map(|&line| line.to_owned()));
        }
        lines
    }

    /// Leaves out what is lost when the text above the fence goes with the code up to line `pick` of those with text.
    /// Right behind a marker, the indent of the fence becomes the gap of the marker, and a line below without it is out
    /// of the item (known issue 43).
    pub fn can_be_behind_marker(&mut self, pick: usize) {
        let with_text: Vec<usize> = (0..self.code.len())
            .filter(|&line| !self.code[line].0.trim().is_empty())
            .collect();
        let line = with_text.get(pick % with_text.len().max(1));
        self.whole_from = line.map_or(0, |line| line + 1);
        self.below = &[];
        // The text below the code has to stay less than four columns in.
        if matches!(self.around.last(), Some(Around::Item("-   "))) {
            self.indent = 0;
        }
    }

    pub fn text(&self) -> String {
        let mut lines = self.lines();
        if matches!(self.around.first(), Some(Around::Quote { .. })) {
            lines.splice(..0, self.item_above.iter().map(|&line| line.to_owned()));
        }
        lines.join(self.ending) + if self.has_end { self.ending } else { "" }
    }
}

/// `line` with tabs for the spaces at its start that end at a tab stop. A tab can be partly prefix and partly code.
fn with_tabs(line: &str) -> String {
    let (mut out, mut spaces) = (String::new(), 0);
    let start = line.len() - line.trim_start_matches([' ', '>']).len();
    for (column, mark) in line[..start].bytes().enumerate() {
        if mark == b' ' {
            spaces += 1;
        } else {
            out.push_str(&" ".repeat(spaces));
            out.push('>');
            spaces = 0;
        }
        if spaces > 0 && (column + 1) % 4 == 0 {
            out.push('\t');
            spaces = 0;
        }
    }
    out + &" ".repeat(spaces) + &line[start..]
}

fn around() -> impl Strategy<Value = Vec<Around>> {
    let around = prop::sample::select(vec![
        Around::Quote { is_bare: true },
        Around::Quote { is_bare: false },
        Around::Item("- "),
        Around::Item("1. "),
        Around::Item("-   "),
    ]);
    prop::collection::vec(around, 0..4)
}

/// Documents with fenced code, in any line ending, with or without a last one.
pub fn document() -> impl Strategy<Value = Document> {
    let code = prop::sample::select(vec![
        "", "", "", "x", "yz é", "  a", " b", "\tc", "> q", " ",
    ]);
    let below: Vec<&[&str]> = vec![
        &[],
        &["", "q"],
        &[">"],
        &["> q"],
        &[">", "> q"],
        &[">   ", ">   q"],
        &[">\t", "> > q"],
    ];
    (
        around(),
        prop::collection::vec((code, any::<u32>()), 0..6),
        prop::sample::select(vec!["```", "~~~", "````"]),
        0..4_usize,
        prop::bool::weighted(0.7),
        any::<[bool; 3]>(),
        prop::sample::select(below),
        prop::sample::select(vec!["\n", "\r\n", "\r"]),
    )
        .prop_map(
            |(
                around,
                code,
                marks,
                indent,
                is_closed,
                [has_end, has_above, is_below_item],
                below,
                ending,
            )| {
                Document {
                    // With a wider gap, the fence would be code by indent.
                    indent: match around.last() {
                        Some(Around::Item("-   ")) if !has_above => indent.min(1),
                        _ => indent,
                    },
                    around,
                    code,
                    fence: Some(marks),
                    whole_from: usize::MAX,
                    is_closed,
                    has_above,
                    item_above: if is_below_item { &["- i", ""] } else { &[] },
                    below,
                    ending,
                    has_end,
                }
            },
        )
}

/// Documents with code by indent, which starts and ends in a line with text.
pub fn indented() -> impl Strategy<Value = Document> {
    let text = prop::sample::select(vec!["x", "yz é", "  a", " b", "\tc", "> q"]);
    let edge = (text, any::<u32>());
    let any_line = prop::sample::select(vec!["", "", "x", "  a", "\tc", "  ", "   "]);
    let middle = prop::collection::vec((any_line, any::<u32>()), 0..3);
    (document(), edge.clone(), middle, prop::option::of(edge)).prop_map(
        |(document, first, middle, last)| {
            let mut code = vec![first];
            if let Some(last) = last {
                code.extend(middle);
                code.push(last);
            }
            Document {
                code,
                fence: None,
                indent: 4,
                has_above: true,
                ..document
            }
        },
    )
}
