//! Properties of parsing that hold for any text.

use nagira_core::ByteRange;
use nagira_markdown::{Block, parse};
use proptest::prelude::*;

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
