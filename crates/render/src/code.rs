//! The code of a document: which language a block of it is in, and what its parts are.

mod kinds;

use nagira_core::{ByteRange, newline};
use nagira_markdown::{Piece, PieceKind, Place, language_name};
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

/// How many characters of a name a tag has.
const TAG_CHARS: usize = 64;

impl Language {
    /// The language that the info string of a code block names.
    #[must_use]
    pub fn of_info(info: &str) -> Option<Self> {
        let name = &info[language_name(info)?];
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

    /// The language of the block of code or HTML that starts with `piece` of `text`.
    fn of_first_piece(text: &str, piece: &Piece) -> Option<Self> {
        // The name is at the start of the info string, which can be long.
        let text = &text[..text.floor_char_boundary(piece.range.start as usize + SEEN_OF_LINE)];
        let info = match piece.kind {
            PieceKind::Html => "html",
            PieceKind::Code(Some(_)) => match piece.language(text) {
                Some(info) => &text[info.start as usize..info.end as usize],
                // Front matter has no info string.
                None if piece.range.start > 0 => return None,
                None if text.starts_with("---") => "yaml",
                None if text.starts_with("+++") => "toml",
                None => return None,
            },
            _ => return None,
        };
        Self::of_info(info)
    }
}

/// The name in `info` for a tag: its first characters, and `…` if there are more. Empty if it names no language.
#[must_use]
pub(crate) fn tag_of(info: &str) -> String {
    let name = language_name(info).map_or("", |name| &info[name]);
    match name.char_indices().nth(TAG_CHARS) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.to_owned(),
    }
}

/// The tag of the block of code that starts with `piece` of `text`. `None` without a fence. The line of the fence can be
/// long, so it is only looked at as far as for the colors.
#[must_use]
pub fn tag_of_piece(text: &str, piece: &Piece) -> Option<String> {
    let start = piece.range.start as usize;
    let fence = start + text[start..piece.content.start as usize].find(['`', '~'])?;
    let seen = &text[..text.floor_char_boundary(fence + SEEN_OF_LINE)];
    let info = piece.language(seen)?;
    Some(tag_of(&seen[info.start as usize..info.end as usize]))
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

/// How far a line of a piece is looked at, in bytes. One that is longer does not fit, whatever marks of quotes and items
/// it starts with. The language of a block is looked for as far.
const SEEN_OF_LINE: usize = 2 * COLORED_BYTES;

/// How far a block of pieces is looked at, in bytes. Lines without code can have many marks of quotes and items. Other
/// code fits well before this.
const SEEN_OF_BLOCK: usize = 8 * COLORED_BYTES;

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

    /// The index of the first piece of the block that `pieces[index]` belongs to.
    #[must_use]
    pub fn first_piece(pieces: &[Piece], index: usize) -> Option<usize> {
        let starts_block = |piece: &Piece| matches!(piece.place, Place::Only | Place::First);
        pieces.get(..=index)?.iter().rposition(starts_block)
    }

    /// The code of the whole block that `pieces[index]` of `text` belongs to. `None` if it is not code or HTML, or if no
    /// part of it can have colors.
    #[must_use]
    pub fn of_piece(text: &str, pieces: &[Piece], index: usize) -> Option<Self> {
        let first = Self::first_piece(pieces, index)?;
        let mut code = Self {
            language: Language::of_first_piece(text, &pieces[first])?,
            text: String::new(),
            starts: Vec::new(),
        };
        let seen = pieces[first].content.start as usize + SEEN_OF_BLOCK;
        let text = &text[..text.floor_char_boundary(seen)];
        for piece in &pieces[first..] {
            let fits = code.push_piece(text, piece);
            if !fits || matches!(piece.place, Place::Only | Place::Last) {
                break;
            }
        }
        (!code.text.is_empty()).then_some(code)
    }

    /// Adds the lines of `piece` of `text`, without the marks and indents around the block. `false` if one does not fit, or
    /// is not all in `text`, which can end before the piece does.
    fn push_piece(&mut self, text: &str, piece: &Piece) -> bool {
        let end = piece.content.end as usize;
        let mut at = piece.content.start as usize;
        loop {
            // Nothing looks further than this, so a long line costs no more than a short one.
            let seen = &text[..text.floor_char_boundary(end.min(at + SEEN_OF_LINE))];
            // After the last line break there is one more line, which can be empty.
            let Some(rest) = seen.get(at..) else {
                return false;
            };
            let (line, ending) = newline::lines(rest).next().unwrap_or_default();
            let next = at + line.len() + ending.len();
            if next == seen.len() && next < end {
                return false;
            }
            // An empty line has no prefix. It can be at the end of the line of the fence, which can be long.
            let prefix = if line.is_empty() {
                0
            } else {
                piece.line_prefix(seen, at)
            };
            if !self.push_line(&line[prefix..], (at + prefix) as u32) {
                return false;
            }
            if ending.is_empty() {
                return true;
            }
            at = next;
        }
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
