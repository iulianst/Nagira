//! The row of a `math` block in Edit mode against the one of Read mode.

use nagira_markdown::split;
use nagira_render::{Item, Row, math_row, reading_items};

#[test]
fn a_math_block_has_the_row_of_read_mode() {
    for source in [
        "```math\nx\n```\n",
        "```math\n```\n",
        "```math\n\n```\n",
        "```math\n\n\n```\n",
        "```math\n\n x\n\n  y\n\n```",
        "a\r\n\r\n~~~ math x\r\nx\r\n~~~\r\n",
        "> ```math\n> x\n>  + y\n>\n> z\n> ```\n",
        ">```math\n>x\n> \ty\n>```\n",
        "- ```math\n  x\n    + y\n  ```\n",
        "1. a\n\n   > ```math\n   > x\n   > + y\n   > ```\n",
        "-\t```math\n\tx\n\n\t  y\n\t```\n",
        "   ```math\n   x\n     y\n z\n   ```\n",
    ] {
        let is_shown = |row: &Row| !row.math.is_empty() || row.text.trim().is_empty();
        let read = reading_items(source)
            .into_iter()
            .find_map(|item| match item {
                Item::Row(row) if is_shown(&row) => Some(row),
                _ => None,
            });
        let read = read.unwrap_or_else(|| panic!("no formula in {source:?}"));
        let pieces = split(source).pieces;
        let piece = pieces.iter().find(|piece| piece.is_math(source));
        let mut row = math_row(source, piece.expect("a block"));
        // The piece starts at its text, and the block of Read mode at its fence.
        row.source = read.source;
        assert_eq!(row, read, "{source:?}");
    }
}
