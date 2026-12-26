//! Documents with a diagram, and edits of it that leave all else as it was.

use std::collections::HashSet;
use std::fmt::Write;

use nagira_core::newline::{LineEnding, dominant, normalize};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{CodeChange, Fenced, Spot};
use nagira_markdown::{Block, parse, split};
use proptest::prelude::*;
use proptest::sample::select;

/// What is before each line of the block, and before its first one.
const AROUND: [(&str, &str); 9] = [
    ("", ""),
    ("> ", "> "),
    (">", ">"),
    ("- ", "  "),
    ("1. ", "   "),
    ("> - ", ">   "),
    ("- > ", "  > "),
    ("> > ", "> > "),
    // Five blanks behind the `-` would be indented code, so it is only used without an indent.
    ("-\t", "\t"),
];

/// A document with a chart, which has another one with the same code behind it if `is_twice` says so.
#[derive(Clone, Debug)]
pub struct Document {
    around: (&'static str, &'static str),
    fence: &'static str,
    indent: &'static str,
    has_text: bool,
    is_twice: bool,
    ending: &'static str,
    has_end: bool,
}

impl Document {
    /// The document with this code in its diagrams.
    pub fn text(&self, code: &str) -> String {
        let (first, others) = self.around;
        let mut lines = Vec::new();
        let code = normalize(code, LineEnding::Lf);
        let blocks = if self.is_twice { 2 } else { 1 };
        for _ in 0..blocks {
            let mut start = first;
            if self.has_text {
                lines.extend([format!("{first}a *b*"), others.trim_end().to_owned()]);
                start = others;
            }
            lines.push(format!("{start}{}{}mermaid", self.indent, self.fence));
            // A blank after a bare `>` would be a part of it.
            let line = |line: &str| match line {
                "" => others.trim_end().to_owned(),
                line => format!("{others}{}{line}", self.indent),
            };
            lines.extend(code.split('\n').map(line));
            lines.push(format!("{others}{}{}", self.indent, self.fence));
            lines.push(String::new());
        }
        if self.has_text {
            lines.push("below [c](d)".to_owned());
        } else {
            lines.pop();
        }
        lines.join(self.ending) + if self.has_end { self.ending } else { "" }
    }
}

pub fn document() -> impl Strategy<Value = Document> {
    (
        select(&AROUND[..]),
        select(vec!["```", "~~~", "`````"]),
        select(vec!["", "", " ", "  "]),
        any::<[bool; 3]>(),
        select(vec!["\n", "\r\n", "\r"]),
    )
        .prop_map(
            |(around, fence, indent, [has_text, is_twice, has_end], ending)| Document {
                around,
                fence,
                indent: if around.1 == "\t" { "" } else { indent },
                has_text,
                is_twice,
                ending,
                has_end,
            },
        )
}

/// The code of each diagram of `text`, and all that is around them, without places.
pub fn blocks_of(text: &str) -> (Vec<String>, String) {
    let mut codes = Vec::new();
    let mut around = String::new();
    describe(&parse(text), &mut codes, &mut around);
    (codes, around)
}

fn describe(blocks: &[Block<'_>], codes: &mut Vec<String>, around: &mut String) {
    for block in blocks {
        match block {
            Block::CodeBlock {
                info, closed, text, ..
            } => {
                let _ = write!(around, "code {info:?} {closed};");
                codes.push(plain(text));
            }
            Block::Quote { blocks, .. } => {
                around.push_str("quote(");
                describe(blocks, codes, around);
                around.push(')');
            }
            Block::List { items, ordered, .. } => {
                let _ = write!(around, "list {ordered:?}(");
                for item in items {
                    describe(&item.blocks, codes, around);
                    around.push(',');
                }
                around.push(')');
            }
            Block::Paragraph { inlines, .. } => {
                let _ = write!(around, "paragraph of {};", inlines.len());
            }
            _ => around.push_str("other;"),
        }
    }
}

/// `code` with `\n` for each line break, and nothing in its blank lines, whose blanks can be of the item around it.
fn plain(code: &str) -> String {
    let code = normalize(code, LineEnding::Lf);
    let own = |line: &'_ str| {
        if line.trim().is_empty() {
            String::new()
        } else {
            line.to_owned()
        }
    };
    code.lines()
        .map(own)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
}

/// `code` after `changes`.
pub fn applied(code: &str, changes: &[CodeChange]) -> String {
    let mut after = code.to_owned();
    for CodeChange { range, text } in changes.iter().rev() {
        after.replace_range(range.start as usize..range.end as usize, text);
    }
    after
}

/// Makes the changes that `act` finds for the first diagram of `text`, and checks that all else is as it was. `None` if
/// there are none.
fn edited<T>(text: &str, action: &T, act: Act<T>) -> Result<Option<Replacement>, String> {
    let pieces = split(text);
    let ending = dominant(text);
    let spot = |piece| Spot {
        text,
        ending,
        split: &pieces,
        piece,
    };
    let fenced = (0..pieces.pieces.len()).find_map(|piece| Fenced::new(spot(piece)));
    let fenced = fenced.ok_or("no closed block")?;
    let code = fenced.code();
    let Some(changes) = act(code, action)? else {
        return Ok(None);
    };
    let made = fenced
        .write(&changes, 0)
        .ok_or("the block does not take it")?
        .made;
    let whole = made.apply(text).ok_or("no text")?;
    let (mut codes, around) = blocks_of(text);
    codes[0] = plain(&applied(code, &changes));
    if blocks_of(&whole) != (codes, around) {
        return Err(format!("another document: {whole:?}"));
    }
    let blank = |text: &'_ str| -> HashSet<String> {
        let is_blank = |line: &&str| line.trim_matches(['>', ' ', '\t']).is_empty();
        let lines = text.split(['\n', '\r']).filter(is_blank);
        lines.map(str::to_owned).collect()
    };
    if !blank(&whole).is_subset(&blank(text)) {
        return Err(format!("a blank line is another one: {whole:?}"));
    }
    Ok(Some(made))
}

/// What an action changes in the code of a diagram, if anything.
type Act<T> = fn(&str, &T) -> Result<Option<Vec<CodeChange>>, String>;

/// `text` after each of the actions, which are then all turned around.
pub fn check<T>(text: &str, actions: &[T], act: Act<T>) -> Result<(), String> {
    let mut now = text.to_owned();
    let mut back = Vec::new();
    for action in actions {
        let Some(made) = edited(&now, action, act).map_err(|why| format!("{why} in {now:?}"))?
        else {
            continue;
        };
        let (start, end) = (made.range.start as usize, made.range.end as usize);
        let end_after = made.range.start + made.text.len() as u32;
        back.push(Replacement {
            range: ByteRange::new(made.range.start, end_after),
            text: now[start..end].to_owned(),
        });
        now = made.apply(&now).ok_or("no text")?;
    }
    while let Some(made) = back.pop() {
        now = made.apply(&now).ok_or("no text")?;
    }
    if now == text {
        Ok(())
    } else {
        Err(format!("{now:?} is not {text:?}"))
    }
}
