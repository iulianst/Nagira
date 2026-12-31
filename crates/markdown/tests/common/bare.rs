//! Blocks without a text to edit, and lines without the markers of the blocks around them.

use nagira_markdown::{Level, Piece, PieceKind};

/// Whether the piece has no text to edit, and is selected whole or not at all.
pub fn is_bare(text: &str, piece: &Piece) -> bool {
    matches!(piece.kind, PieceKind::Table | PieceKind::Rule) || piece.is_drawn(text)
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
