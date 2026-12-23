//! What the pieces of a document show, for tests that compare two documents.

use nagira_core::ByteRange;
use nagira_markdown::edit::read;
use nagira_markdown::{Level, Piece, PieceKind, Split};

/// The text that a piece shows.
pub fn shown(text: &str, split: &Split, piece: &Piece) -> String {
    match piece.kind {
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty => {
            let reading = read(text, piece, &split.definitions);
            let shown = reading.shown.iter();
            shown.map(|shown| shown.text.as_ref()).collect()
        }
        PieceKind::Table | PieceKind::Rule => String::new(),
        _ => {
            let content = piece.content.start as usize..piece.content.end as usize;
            let mut start = content.start;
            let mut out = String::new();
            for line in text[content].split_inclusive(['\r', '\n']) {
                let prefix = piece.line_prefix(text, start).min(line.len());
                out.push_str(&line[prefix..]);
                start += line.len();
            }
            out
        }
    }
}

/// The letters and digits that show in `range`.
pub fn letters(text: &str, split: &Split, range: ByteRange) -> String {
    let mut out = String::new();
    for piece in &split.pieces {
        match piece.kind {
            PieceKind::Table | PieceKind::Rule => {}
            PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty => {
                let reading = read(text, piece, &split.definitions);
                let is_in = |place: &std::ops::Range<usize>| {
                    place.start < range.end as usize && (range.start as usize) < place.end
                };
                let shown = reading.shown.iter().filter(|shown| is_in(&shown.range));
                out.extend(shown.map(|shown| shown.text.as_ref()));
            }
            _ => {
                let mut start = piece.content.start as usize;
                for line in text[start..piece.content.end as usize].split_inclusive(['\r', '\n']) {
                    let prefix = piece.line_prefix(text, start).min(line.len());
                    let from = (start + prefix).max(range.start as usize);
                    let to = (start + line.len()).min(range.end as usize);
                    out.push_str(text.get(from..to).unwrap_or_default());
                    start += line.len();
                }
            }
        }
    }
    out.retain(char::is_alphanumeric);
    out
}

/// `text` with one space between its words.
pub fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a line of the piece is without some of the markers and indent around it. What it is then depends
/// on the line before it.
pub fn has_bare_line(text: &str, piece: &Piece) -> bool {
    let quotes = piece
        .levels
        .iter()
        .filter(|level| matches!(level, Level::Quote))
        .count();
    let widths = piece.levels.iter().map(|level| match level {
        Level::Quote => 1,
        Level::Item(item) => item.width,
    });
    let width: usize = widths.sum();
    let lines = &text[piece.range.start as usize..piece.range.end as usize];
    let mut lines = lines
        .split(['\r', '\n'])
        .skip(1)
        .filter(|line| !line.trim().is_empty());
    lines.any(|line| {
        let around = line
            .chars()
            .take_while(|char| matches!(char, ' ' | '\t' | '>'));
        let column = around.clone().fold(0, |column, char| match char {
            '\t' => (column / 4 + 1) * 4,
            _ => column + 1,
        });
        column < width || around.filter(|char| *char == '>').count() < quotes
    })
}
