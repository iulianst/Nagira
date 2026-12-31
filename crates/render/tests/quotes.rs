//! Read mode, which has the quotes of the document tree, and Edit mode, which has those of the pieces, show the same.

use nagira_core::newline::LineEnding;
use nagira_markdown::edit::Spot;
use nagira_markdown::split;
use nagira_render::{Item, Quotes, reading_items};
use proptest::prelude::*;

/// Where the item starts, and how deep it is.
fn place_of(item: &Item) -> (u32, u32) {
    match item {
        Item::Row(row) => (row.source.start, row.depth),
        Item::Table(table) => (table.source.start, table.depth),
    }
}

/// Compares the quotes of each item with those of the piece that it is in.
fn assert_same(text: &str) {
    let split = split(text);
    let quotes = |piece: usize| Quotes::of(&split.pieces[piece].levels);
    let items = reading_items(text);
    let piece_of = |item: &Item| {
        let (start, _) = place_of(item);
        split.pieces.partition_point(|own| own.range.end <= start)
    };
    for (index, item) in items.iter().enumerate() {
        let piece = piece_of(item);
        // In Read mode, a marker with a row of its own is only in what is around its item.
        if place_of(item).1 as usize != split.pieces[piece].levels.len() {
            continue;
        }
        let below = items.get(index + 1).map(piece_of);
        let own = match below {
            Some(below) if below == piece => quotes(piece).above(quotes(piece), usize::MAX),
            Some(below) if below == piece + 1 => {
                let at = Spot {
                    text,
                    ending: LineEnding::Lf,
                    split: &split,
                    piece: below,
                };
                quotes(piece).above(quotes(below), at.shared_with_above())
            }
            // Read mode shows nothing for a piece between them, such as a quote without text.
            Some(_) => continue,
            None => quotes(piece),
        };
        assert_eq!(item.quotes(), own, "item {index} of {text:?}");
    }
}

#[test]
fn a_list_in_a_quote_and_a_quote_in_a_list_are_the_same_in_both_modes() {
    for text in [
        "> a\n> > b\n> c\n>\n> - d\n>\n>   > e\n",
        "- a\n\n  > b\n\n  > c\n- > d\n  >\n  > e\n",
        "1. > - a\n   >\n   >   b\n",
        "> a\n\n> b\n",
        "> a\nb\n\n> c",
    ] {
        assert_same(text);
    }
}

proptest! {
    #[test]
    fn quotes_are_the_same_in_both_modes(
        lines in prop::collection::vec("(> ?|  |- |1\\. ){0,3}(a|# b|---|```|\\| c \\||\\$\\$x\\$\\$|)", 1..10),
        ending in prop::sample::select(vec!["\n", "\r\n", "\r"]),
    ) {
        assert_same(&lines.join(ending));
    }
}
