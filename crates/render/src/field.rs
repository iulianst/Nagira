//! What an editor's field for a piece shows. The field holds the source of the piece, and hides the
//! syntax in it, so a place in the field is a place in the document.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_markdown::{CellText, Definitions, InlineKind, Piece, PieceKind, Signs, inlines};

use crate::{Span, Style};

/// Fills the place of a formula in the text of a field. It is no blank, so that a step by words stops at a formula, and
/// nobody types it, so that a space typed over one is told from what was there.
const FORMULA: char = '\u{1a}';

/// The text of an editor's field, and how it is drawn. All ranges are in `text`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    /// Stands for the content of the piece byte for byte: it is as long, and differs only in units
    /// and in a lone `\r`, which is a `\n` here.
    pub text: String,
    /// What is not drawn, in order and apart.
    pub hidden: Vec<ByteRange>,
    /// What the caret passes and an edit removes as a whole, in order.
    pub units: Vec<Unit>,
    /// What is styled.
    pub spans: Vec<Span>,
}

/// A part of a field that is one character to its user.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unit {
    /// Where it is.
    pub range: ByteRange,
    /// What it is.
    pub kind: UnitKind,
}

/// What a unit is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnitKind {
    /// A line break, with the syntax around it. It shows a space, or a line break for a hard one.
    Break,
    /// An escape or entity.
    Character,
    /// An image, which is all hidden: the view draws it.
    Image {
        /// Its text, for when it is not drawn.
        alt: String,
    },
    /// A formula, which is all hidden: the view draws it.
    Math {
        /// Its LaTeX.
        tex: String,
        /// The signs around it.
        signs: Signs,
        /// Whether it has a line of its own among text.
        is_apart: bool,
    },
}

/// The field for `piece` of `text`. A table or a rule has everything hidden: it is drawn as in Read
/// mode.
#[must_use]
pub fn field(text: &str, piece: &Piece, definitions: &Definitions) -> Field {
    let start = piece.content.start as usize;
    let mut builder = Builder::new(&text[start..piece.content.end as usize]);
    match piece.kind {
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Cell => {
            let is_paragraph = piece.kind == PieceKind::Paragraph;
            builder.words(start, &inlines(text, piece, definitions), is_paragraph);
        }
        PieceKind::Code(_) | PieceKind::Html | PieceKind::Source => builder.lines(text, piece),
        PieceKind::Table | PieceKind::Rule | PieceKind::Empty => {}
    }
    builder.finish()
}

/// The field for the cell with `content` in `text`. A `|` in it, which is written `\|`, shows without the backslash.
#[must_use]
pub fn cell_field(text: &str, content: ByteRange, definitions: &Definitions) -> Field {
    let cell = CellText::new(text, content);
    let mut builder = Builder::new(&cell.text);
    builder.words(0, &inlines(&cell.text, &cell.piece(), definitions), false);
    builder.widen(&cell.text);
    builder.finish()
}

struct Builder {
    text: String,
    /// Whether each byte of `text` is drawn.
    shown: Vec<bool>,
    units: Vec<Unit>,
    spans: Vec<Span>,
}

impl Builder {
    /// Shows nothing of `content` yet.
    fn new(content: &str) -> Self {
        Self {
            text: content.to_owned(),
            shown: vec![false; content.len()],
            units: Vec::new(),
            spans: Vec::new(),
        }
    }

    fn finish(self) -> Field {
        Field {
            hidden: hidden(&self.shown),
            text: self.text,
            units: self.units,
            spans: self.spans,
        }
    }

    /// Makes place for the backslash of each `|` in `source`, the text of a cell. It is hidden after the `|`.
    fn widen(&mut self, source: &str) {
        let pipes: Vec<_> = source.match_indices('|').map(|(at, _)| at).collect();
        for at in pipes.iter().rev() {
            self.text.insert(at + 1, ' ');
            self.shown.insert(at + 1, false);
            let is_in =
                |unit: &Unit| unit.range.start as usize <= *at && *at < unit.range.end as usize;
            if self.shown[*at] && !self.units.iter().any(is_in) {
                let next = self
                    .units
                    .partition_point(|unit| (unit.range.start as usize) < *at);
                let range = byte_range(&(*at..at + 1));
                let kind = UnitKind::Character;
                self.units.insert(next, Unit { range, kind });
            }
        }
        let moved = |at: u32| at + pipes.partition_point(|pipe| (*pipe as u32) < at) as u32;
        let units = self.units.iter_mut().map(|unit| &mut unit.range);
        for range in units.chain(self.spans.iter_mut().map(|span| &mut span.range)) {
            *range = ByteRange::new(moved(range.start), moved(range.end));
        }
    }

    /// Shows a paragraph, heading or cell, whose content is at `start` of its text. In a paragraph a formula can have a
    /// line of its own.
    fn words(
        &mut self,
        start: usize,
        inlines: &[nagira_markdown::InlineRange],
        is_paragraph: bool,
    ) {
        let place = |range: ByteRange| range.start as usize - start..range.end as usize - start;
        // Spaces at the end are in no construct, but a user who types one has to see it.
        let end = self.text.trim_end_matches([' ', '\t']).len();
        self.shown[end..].fill(true);
        // How far what stands directly in the paragraph goes.
        let mut outer = 0;
        for inline in inlines {
            let range = place(inline.range);
            let is_direct = outer <= range.start;
            outer = outer.max(range.end);
            match &inline.kind {
                InlineKind::Text | InlineKind::Html => self.shown[range].fill(true),
                InlineKind::Math { tex, signs } => {
                    let is_among = is_paragraph && is_direct && inlines.len() > 1;
                    let kind = UnitKind::Math {
                        tex: tex.clone(),
                        signs: *signs,
                        is_apart: *signs == Signs::Dollars && is_among,
                    };
                    let filled = FORMULA.to_string().repeat(range.len());
                    self.unit(range.clone(), &filled, kind);
                    self.shown[range].fill(false);
                }
                InlineKind::Code { content } => self.shown[place(*content)].fill(true),
                // One that does not fit in the bytes of its source shows as written.
                InlineKind::Character(shown) if shown.len() > range.len() => {
                    self.shown[range].fill(true);
                }
                InlineKind::Character(shown) => self.unit(range, shown, UnitKind::Character),
                InlineKind::SoftBreak => self.unit(range, " ", UnitKind::Break),
                InlineKind::HardBreak => self.unit(range, "\n", UnitKind::Break),
                InlineKind::Image { alt } => {
                    let alt = alt.clone();
                    self.unit(range, "", UnitKind::Image { alt });
                }
                InlineKind::Emphasis
                | InlineKind::Strong
                | InlineKind::Strikethrough
                | InlineKind::Link { .. } => {}
            }
        }
        for inline in inlines {
            let (range, style) = match inline.kind {
                InlineKind::Code { content } => (content, Style::Code),
                InlineKind::Emphasis => (inline.range, Style::Emphasis),
                InlineKind::Strong => (inline.range, Style::Strong),
                InlineKind::Strikethrough => (inline.range, Style::Strikethrough),
                InlineKind::Link { .. } => (inline.range, Style::Link),
                _ => continue,
            };
            self.span(place(range), style);
        }
    }

    /// Shows the lines of code, HTML or source as written, without what the containers add.
    fn lines(&mut self, text: &str, piece: &Piece) {
        let start = piece.content.start as usize;
        let mut at = 0;
        while at < self.text.len() {
            let rest = &self.text[at..];
            let line = rest.find(['\r', '\n']).unwrap_or(rest.len());
            let ending = match &rest.as_bytes()[line..] {
                [b'\r', b'\n', ..] => 2,
                [] => 0,
                _ => 1,
            };
            let prefix = piece.line_prefix(text, start + at).min(line);
            let end = at + line + ending;
            self.shown[at + prefix..at + line].fill(true);
            if ending > 0 {
                self.unit(at + line..end, "\n", UnitKind::Break);
            }
            at = end;
        }
    }

    /// Puts `shown` at the start of `range` and hides the rest of it.
    fn unit(&mut self, range: Range<usize>, shown: &str, kind: UnitKind) {
        let padding = " ".repeat(range.len() - shown.len());
        self.text
            .replace_range(range.clone(), &format!("{shown}{padding}"));
        self.shown[range.clone()].fill(false);
        self.shown[range.start..range.start + shown.len()].fill(true);
        self.units.push(Unit {
            range: byte_range(&range),
            kind,
        });
    }

    /// Styles what is shown of `range`. A formula is, as a picture.
    fn span(&mut self, range: Range<usize>, style: Style) {
        let shown = &self.shown[range.clone()];
        let first = shown.iter().position(|shown| *shown);
        let last = shown.iter().rposition(|shown| *shown);
        let letters = first
            .zip(last)
            .map(|(first, last)| byte_range(&(range.start + first..range.start + last + 1)));
        let ByteRange { start, end } = byte_range(&range);
        let next = self.units.partition_point(|unit| unit.range.start < start);
        let inside = self.units[next..]
            .iter()
            .take_while(|unit| unit.range.start < end);
        let formulas = inside
            .filter(|unit| matches!(unit.kind, UnitKind::Math { .. }))
            .map(|unit| unit.range);
        let all = formulas
            .chain(letters)
            .reduce(|a, b| ByteRange::new(a.start.min(b.start), a.end.max(b.end)));
        if let Some(range) = all {
            self.spans.push(Span { range, style });
        }
    }
}

/// The runs of bytes that are not shown.
fn hidden(shown: &[bool]) -> Vec<ByteRange> {
    let mut at = 0;
    let mut out = Vec::new();
    for run in shown.chunk_by(|a, b| a == b) {
        if !run[0] {
            out.push(byte_range(&(at..at + run.len())));
        }
        at += run.len();
    }
    out
}

fn byte_range(range: &Range<usize>) -> ByteRange {
    ByteRange::new(range.start as u32, range.end as u32)
}

#[cfg(test)]
mod tests;
