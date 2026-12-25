//! What is left of the last block, if that is code or HTML.

use super::super::code_line::{Lines, Start, rest_of_line};
use super::super::join::text_start;
use super::{Cut, shared_between};
use crate::indent::{TAB, Walk};
use crate::pieces::{Level, line_start};

impl Cut<'_> {
    /// `markers` with what is left of the last block, which is code or HTML, after byte `end`. The caret is where
    /// that starts. The pieces from `from` on, up to the last one, go.
    pub(super) fn code_of_last(&self, mut markers: String, from: usize, end: usize) -> Lines {
        let last = self.last;
        let (text, start) = (last.text, text_start(last));
        let content = last.piece().content;
        let first = last.after_prefix(content.start as usize);
        if content.is_empty() {
            return Lines {
                caret: markers.len() + first - start,
                text: markers + &text[start..last.block_end()],
                ..Lines::default()
            };
        }
        let rest = last
            .after_prefix(end)
            .clamp(first, last.block_end().max(first));
        let line = line_start(text, first);
        let is_moved = markers != text[last.block_start()..start];
        // The first space after a `>` belongs to it, so an indent needs one more.
        if is_moved && markers.ends_with('>') && text[start..].starts_with([' ', '\t']) {
            markers.push(' ');
        }
        // Right behind a marker or below an item, the indent of a fence counts for the item.
        let needs_fence_indent =
            is_moved && last.item().is_some() || self.is_below_other_item(from);
        let on_line = last.markers_on(line);
        let (above, own, markers) = if last.block_start() < line {
            // The markers are on the line of the fence.
            let own = text[line..first].to_owned();
            (markers + &text[start..line], own, on_line)
        } else if is_moved {
            let (own, column) = self.moved_start(markers, first);
            (String::new(), own, Some(column))
        } else {
            (String::new(), markers + &text[start..first], on_line)
        };
        let start = Start {
            own: &own,
            markers,
            needs_fence_indent,
        };
        let lines = last.code_lines(first..rest, ["", ""], &start);
        let below = rest + rest_of_line(text, rest).len();
        let below = text.get(below..last.block_end()).unwrap_or_default();
        Lines {
            text: [&above, &lines.text, below].concat(),
            caret: above.len() + lines.caret,
            ..lines
        }
    }

    /// `markers` with the indent of the code on the line after them, which goes up to byte `first`. Also gives the
    /// column where the markers end.
    fn moved_start(&self, markers: String, first: usize) -> (String, usize) {
        let last = self.last;
        let line = &last.text[last.block_start()..first];
        let (mut own, mut new) = (Walk::new(line), Walk::new(&markers));
        own.levels(
            last.piece().levels.iter().copied(),
            last.piece().has_marker(),
        );
        new.go_to(markers.len());
        let column = new.column();
        let indent = &line[text_start(last) - last.block_start()..];
        // A tab is as wide as its place on the line says, and that changes.
        if indent.contains('\t') && own.column() % TAB != column % TAB {
            return (markers + &" ".repeat(last.piece().code_indent()), column);
        }
        (markers + indent, column)
    }

    /// Whether the last block comes below an item that it was not in, when the pieces from `from` on go, and the indent
    /// before its fence takes it into that item.
    fn is_below_other_item(&self, from: usize) -> bool {
        let Some(above) = from.checked_sub(1) else {
            return false;
        };
        let above = self.first.at_piece(above);
        let shared = shared_between(above, from, self.last.piece);
        let last = self.last.piece();
        // Behind a quote or marker of its own, the fence cannot reach the item.
        let level = above.piece().levels.get(shared);
        last.levels.len() == shared
            && matches!(level, Some(Level::Item(item)) if item.width <= last.code_indent())
    }
}
