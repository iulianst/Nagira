//! The code of a document: which language a block of it is in, and what its parts are.

mod kinds;

use nagira_core::{ByteRange, newline};
use rune_highlights::{Highlighter, Lang};

use kinds::kind_of;

/// A programming language that has colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Language(Lang);

/// Names that the engine lacks, each with the one that it is read as.
const ADDED: [(&str, &str); 23] = [
    ("node", "javascript"),
    ("python3", "python"),
    ("py3", "python"),
    ("posh", "powershell"),
    ("obj-c", "objective-c"),
    ("ndjson", "jsonl"),
    ("geojson", "json"),
    ("webmanifest", "json"),
    ("xhtml", "html"),
    ("udiff", "diff"),
    ("cfg", "ini"),
    ("conf", "ini"),
    ("shell-script", "shellscript"),
    ("nasm", "asm"),
    ("jenkinsfile", "groovy"),
    ("arduino", "cpp"),
    ("mysql", "sql"),
    ("postgresql", "sql"),
    ("postgres", "sql"),
    ("plpgsql", "sql"),
    ("sqlite", "sql"),
    ("math", "latex"),
    ("katex", "latex"),
];

/// Names of the engine for what is not code: sessions in a shell with what the commands printed, tables and logs.
/// They are names and not languages, since the first two are names of the shell, and `sh` is code.
const NOT_CODE: [&str; 5] = ["console", "shellsession", "csv", "tsv", "log"];

impl Language {
    /// The language that the info string of a code block names.
    #[must_use]
    pub fn of_info(info: &str) -> Option<Self> {
        let word = info.trim_start().trim_start_matches(['{', '.']);
        let is_in_name = |c: char| c.is_ascii_alphanumeric() || "+#-_.".contains(c);
        let end = word.find(|c| !is_in_name(c)).unwrap_or(word.len());
        let name = &word[..end];
        if NOT_CODE
            .iter()
            .any(|other| other.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let known = ADDED
            .iter()
            .find(|(added, _)| added.eq_ignore_ascii_case(name))
            .map_or(name, |(_, known)| known);
        Lang::from_name(known)
            .filter(|&lang| lang != Lang::PLAIN)
            .map(Self)
    }
}

/// What a part of code is. The view layer maps this to a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeKind {
    /// A comment.
    Comment,
    /// A keyword, a tag or a line for the preprocessor.
    Keyword,
    /// A string, or other text that stands for itself.
    String,
    /// A number, a constant or an escape in a string.
    Constant,
    /// A function, a property or a key.
    Function,
    /// A type.
    Type,
}

/// A part of the colored text of a [`Code`], or of a shown text, that has a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeSpan {
    /// Byte offsets into that text.
    pub range: ByteRange,
    /// What the part is.
    pub kind: CodeKind,
}

/// How much of a block gets colors, in bytes. Some code takes the engine a time that grows with the square of its size.
pub const COLORED_BYTES: usize = 16 * 1024;

/// The part of a code block that gets colors, as the engine reads it.
#[derive(Clone, Debug)]
pub struct Code {
    language: Language,
    /// Whole lines, with `\n` between them.
    text: String,
    /// Places in `text` and where they are in the source, for each line where the distance between the two changes.
    starts: Vec<(u32, u32)>,
}

impl Code {
    /// The code of a row, from its shown text. `None` if no part of it can have colors.
    #[must_use]
    pub fn of_text(language: Language, shown: &str) -> Option<Self> {
        let mut code = Self {
            language,
            text: String::with_capacity(shown.len().min(COLORED_BYTES)),
            starts: Vec::new(),
        };
        // The lines that fit, with two bytes for each break, end well before this. So one that is cut here never fits,
        // and the rest of a long text is not looked at.
        let seen = &shown[..shown.floor_char_boundary(3 * COLORED_BYTES)];
        let mut at = 0;
        for (line, ending) in newline::lines(seen) {
            if !code.push_line(line, at) {
                break;
            }
            at += (line.len() + ending.len()) as u32;
        }
        (!code.text.is_empty()).then_some(code)
    }

    /// Adds `line`, which is at `at` in the source. `false` if it does not fit.
    fn push_line(&mut self, line: &str, at: u32) -> bool {
        let last = self.starts.last().copied();
        let line_break = if last.is_some() { "\n" } else { "" };
        if self.text.len() + line_break.len() + line.len() > COLORED_BYTES {
            return false;
        }
        self.text.push_str(line_break);
        let start = self.text.len() as u32;
        if last.is_none_or(|(text, source)| start - text != at - source) {
            self.starts.push((start, at));
        }
        self.text.push_str(line);
        true
    }

    /// The language that it is in.
    #[must_use]
    pub fn language(&self) -> Language {
        self.language
    }

    /// The text that the engine reads.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What each part of `text` is, in order. No span goes over a line break. This is the slow step.
    #[must_use]
    pub fn spans(&self) -> Vec<CodeSpan> {
        Highlighter::new()
            .highlight(self.language.0, &self.text)
            .into_iter()
            .filter_map(|(range, token)| {
                let range = ByteRange::new(range.start as u32, range.end as u32);
                kind_of(token).map(|kind| CodeSpan { range, kind })
            })
            .collect()
    }

    /// Those of `spans` that are in the range `part` of the source, each counted from the start of `part`.
    pub fn placed<'a>(
        &'a self,
        spans: &'a [CodeSpan],
        part: ByteRange,
    ) -> impl Iterator<Item = CodeSpan> + 'a {
        let mut starts = self.starts.iter().copied().peekable();
        let mut line = (0, 0);
        let in_source = spans.iter().map(move |span| {
            while let Some(next) = starts.next_if(|(text, _)| *text <= span.range.start) {
                line = next;
            }
            let (text, source) = line;
            let moved = |place: u32| place - text + source;
            (moved(span.range.start), moved(span.range.end), span.kind)
        });
        in_source
            .skip_while(move |(start, ..)| *start < part.start)
            .take_while(move |(_, end, _)| *end <= part.end)
            .map(move |(start, end, kind)| CodeSpan {
                range: ByteRange::new(start - part.start, end - part.start),
                kind,
            })
    }
}

#[cfg(test)]
mod tests;
