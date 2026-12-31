//! The code of a document, as its field on the page has it and as Markdown reads it.

use nagira_markdown::{Piece, PieceKind, split};
use rune_markdown::{Event, Options, Parser, Tag, TagEnd};

/// A place in the code: where it is in the document, and in the field.
pub type At = (usize, usize);

pub const fn is_code_piece(piece: &Piece) -> bool {
    matches!(piece.kind, PieceKind::Code(_))
}

pub fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind(['\r', '\n']).map_or(0, |at| at + 1)
}

pub fn line_end(text: &str, at: usize) -> usize {
    text[at..]
        .find(['\r', '\n'])
        .map_or(text.len(), |end| at + end)
}

/// The start of `line` up to byte `end`, with spaces for its tabs.
fn without_tabs(line: &str, end: usize) -> String {
    let mut out = String::new();
    for mark in line[..end].chars() {
        match mark {
            '\t' => out.push_str(&" ".repeat(4 - out.len() % 4)),
            _ => out.push(mark),
        }
    }
    out
}

/// The blocks and texts of a document as Markdown reads them, and its code. Without tables, the rows of one would be a
/// paragraph, which can go on over a line without the marks around it.
pub fn read(text: &str) -> (Vec<String>, String) {
    let (mut blocks, mut code, mut is_code) = (Vec::new(), String::new(), false);
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        match &event {
            Event::Start(Tag::CodeBlock(_)) => is_code = true,
            Event::End(TagEnd::CodeBlock) => is_code = false,
            Event::Text(text) if is_code => {
                code.push_str(text);
                continue;
            }
            _ => {}
        }
        blocks.push(format!("{event:?}"));
    }
    (blocks, with_newlines(&code))
}

pub fn with_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The code of a document, as its field on the page has it.
pub struct Field {
    /// Its lines without prefixes.
    pub code: String,
    /// Each place in it: where it is in the document, and in `code`.
    pub places: Vec<At>,
    /// What each line reads as that starts with a tab that is partly its prefix.
    starts: Vec<Option<String>>,
    pub is_closed: bool,
}

/// `line` without its prefix of `prefix` bytes, where a tab after that is partly in the prefix.
fn start_of_code(piece: &Piece, line: &str, prefix: usize) -> Option<String> {
    let own = line[prefix..].strip_prefix('\t')?;
    if !line[..prefix]
        .trim_start_matches([' ', '\t', '>'])
        .is_empty()
    {
        // Behind a marker, it is what the parser says.
        return read(line).1.split('\n').next().map(str::to_owned);
    }
    let spaces = without_tabs(line, prefix + 1);
    let columns = piece.line_prefix(&(spaces.clone() + "x"), 0);
    let is_whole = columns == without_tabs(line, prefix).len();
    (!is_whole).then(|| spaces[columns..].to_owned() + own)
}

impl Field {
    /// `None` for code without a line: the caret is behind its fence then, where one types the language.
    pub fn of(text: &str) -> Option<Self> {
        let split = split(text);
        let piece = split.pieces.iter().find(|piece| is_code_piece(piece))?;
        let start = piece.content.start as usize;
        // Long code is cut into pieces.
        let last = split.pieces.iter().rfind(|piece| is_code_piece(piece))?;
        let end = last.content.end as usize;
        let mut field = Self {
            code: String::new(),
            places: Vec::new(),
            starts: Vec::new(),
            is_closed: matches!(piece.kind, PieceKind::Code(Some(fence)) if fence.closed),
        };
        let mut line = start;
        for source in with_newlines(&text[start..end]).split('\n') {
            let prefix = piece.line_prefix(text, line).min(source.len());
            let own = &source[prefix..];
            let ends = own.char_indices().map(|(at, _)| at).chain([own.len()]);
            let whole = &text[line_start(text, line)..line + source.len()];
            let before = whole.len() - own.len();
            field.starts.push(start_of_code(piece, whole, before));
            let at_code = field.code.len();
            field
                .places
                .extend(ends.map(|at| (line + prefix + at, at_code + at)));
            field.code.extend([own, "\n"]);
            line += source.len();
            line += if text[line..].starts_with("\r\n") {
                2
            } else {
                1
            };
        }
        field.code.pop();
        let has_line = piece.kind == PieceKind::Code(None) || text[..start].ends_with(['\r', '\n']);
        has_line.then_some(field)
    }

    /// The code as Markdown reads it.
    pub fn read(&self) -> String {
        let line =
            |(own, start): (&str, &Option<String>)| start.as_deref().unwrap_or(own).to_owned();
        let lines = self.code.split('\n').zip(&self.starts).map(line);
        lines.collect::<Vec<_>>().join("\n")
    }

    /// What it reads as with `new` between two places in it.
    pub fn read_with(&self, start: usize, end: usize, new: &str) -> String {
        let line_of = |at: usize| self.code[..at].matches('\n').count();
        let is_start = |at: usize| self.code[..at].is_empty() || self.code[..at].ends_with('\n');
        let read = self.read();
        let lines: Vec<&str> = read.split('\n').collect();
        let mut out: String = lines[..line_of(start)]
            .iter()
            .flat_map(|line| [line, "\n"])
            .collect();
        let head = self.code[..start].rsplit('\n').next().unwrap_or_default();
        out.push_str(&match &self.starts[line_of(start)] {
            Some(read) if !is_start(start) => {
                let own = self.code[start..].split('\n').next().unwrap_or_default();
                read[..read.len() - own.len()].to_owned()
            }
            _ => head.to_owned(),
        });
        out.push_str(new);
        // Only at the start of a line is a part of a tab its prefix.
        let last = line_of(end);
        if is_start(end) && (out.is_empty() || out.ends_with('\n')) {
            out.push_str(lines[last]);
        } else {
            out.push_str(self.code[end..].split('\n').next().unwrap_or_default());
        }
        for line in &lines[last + 1..] {
            out.extend(["\n", line]);
        }
        out
    }
}

/// Whether the code that Markdown reads is `code`. The last line break of a block is not in its lines, and blank lines at
/// the end of open code can be outside. The parser leaves the indent of an item in a blank line, so only the other lines
/// have to be the same to the letter.
pub fn is_code(read: &str, code: &str, is_closed: bool) -> bool {
    let without_blanks = |code: &str| -> String {
        let line = |line: &str| if line.trim().is_empty() { "" } else { line }.to_owned() + "\n";
        code.split('\n').map(line).collect()
    };
    let (read, code) = (
        without_blanks(read.strip_suffix('\n').unwrap_or(read)),
        without_blanks(code),
    );
    read == code || !is_closed && read.trim_end() == code.trim_end()
}
