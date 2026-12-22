//! Properties of parsing that hold for any text.

use nagira_core::ByteRange;
use nagira_markdown::{Block, PIECE_BYTES, PieceKind, parse, split};
use proptest::prelude::*;

mod common;

/// Every block's range, outer blocks before the ones inside them.
fn ranges(blocks: &[Block<'_>], out: &mut Vec<ByteRange>) {
    for block in blocks {
        match block {
            Block::Heading { range, .. }
            | Block::Paragraph { range, .. }
            | Block::CodeBlock { range, .. }
            | Block::ThematicBreak { range }
            | Block::Table { range, .. } => out.push(*range),
            Block::Quote { range, blocks } => {
                out.push(*range);
                ranges(blocks, out);
            }
            Block::List { range, items, .. } => {
                out.push(*range);
                for item in items {
                    out.push(item.range);
                    ranges(&item.blocks, out);
                }
            }
        }
    }
}

/// Text made of pieces that open and close Markdown constructs.
fn markdown() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "a", "é", " ", "  ", "\n", "\r\n", "# ", "> ", "- ", "1. ", "```", "~~~", "`", "*", "**",
        "~", "[", "](x)", "!", "|", "---", "+++", "<div>", "</div>", "<b>", "\t", "\\",
    ]);
    prop::collection::vec(piece, 0..60).prop_map(|pieces| pieces.concat())
}

/// Checks that the pieces of `text` cover it in whole lines, each with its content inside.
fn check_pieces(text: &str) -> Result<(), String> {
    let pieces = split(text).pieces;
    if pieces.is_empty() {
        let blank = text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
        return if blank {
            Ok(())
        } else {
            Err("no pieces".into())
        };
    }
    let mut at = 0;
    for piece in &pieces {
        let fail = |what: &str| Err(format!("{what}: {piece:?} of {text:?}"));
        let (start, end) = (piece.range.start as usize, piece.range.end as usize);
        let content = piece.content;
        if start != at || end <= start {
            return fail("not in order");
        }
        let split_crlf = text[..start].ends_with('\r') && text[start..].starts_with('\n');
        if split_crlf || !(start == 0 || text[..start].ends_with(['\r', '\n'])) {
            return fail("not at a line");
        }
        if content.start < piece.range.start || content.end > piece.range.end {
            return fail("content outside");
        }
        let Some(content) = text.get(content.start as usize..content.end as usize) else {
            return fail("content inside a character");
        };
        let long = text.len() > PIECE_BYTES;
        if piece.kind == PieceKind::Source && !content.contains("]:") && !long {
            return fail("source without a definition");
        }
        at = end;
    }
    if at == text.len() {
        Ok(())
    } else {
        Err(format!("ends at {at} of {text:?}"))
    }
}

#[test]
fn the_pieces_of_every_file_cover_it() {
    for (name, text) in common::files() {
        check_pieces(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.400}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn the_pieces_of_a_nested_document_cover_it(text in common::nested()) {
        prop_assert_eq!(check_pieces(&text), Ok(()));
    }

    #[test]
    fn the_pieces_of_any_text_cover_it(text in markdown()) {
        prop_assert_eq!(check_pieces(&text), Ok(()));
    }
}

proptest! {
    #[test]
    fn every_range_slices_the_text(text in markdown()) {
        let mut found = Vec::new();
        ranges(&parse(&text), &mut found);
        for range in found {
            let (start, end) = (range.start as usize, range.end as usize);
            prop_assert!(text.get(start..end).is_some(), "{range:?} of {text:?}");
        }
    }
}
