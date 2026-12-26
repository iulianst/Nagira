//! Edits of the text of one cell of a table. They are made as in a paragraph, in the text as its formats are read,
//! and then written in the table. A `|` gets the backslash that it needs there: it is the only one an edit adds.

use nagira_core::newline::is_break;
use nagira_core::{ByteRange, Replacement};

use super::format::{Near, set_format_like};
use super::table::{enclosed, is_header, space_before_end, stands};
use super::{
    Edited, Format, Formats, Kept, LinkParts, Shifted, Spot, State, delete, format_state,
    formats_at, has_word_at, insert, link_at, set_link, source,
};
use crate::pieces::{Piece, PieceKind, Split, split};
use crate::table::{Cell, CellText, DASHES, Grid, GridLine, SPACES, escaped};

/// A cell that is edited. The ranges that its methods take and give are in the document.
#[derive(Clone, Debug)]
pub struct CellSpot<'a> {
    table: Spot<'a>,
    grid: &'a Grid,
    cell: Cell,
    inner: CellText,
    split: Split,
}

impl<'a> CellSpot<'a> {
    /// The cell `cell` of `grid`, the cells of the piece of `table`.
    #[must_use]
    pub fn new(table: Spot<'a>, grid: &'a Grid, cell: Cell) -> Self {
        let inner = CellText::new(table.text, cell.content);
        Self {
            split: Split::alone(inner.piece(), table.split.definitions.clone()),
            table,
            grid,
            cell,
            inner,
        }
    }

    /// The text of the cell, as one piece.
    pub(super) fn spot(&self) -> Spot<'_> {
        Spot {
            text: &self.inner.text,
            ending: self.table.ending,
            split: &self.split,
            piece: 0,
        }
    }

    /// Where byte `at` of the document is in the text of the cell.
    pub(super) fn inner(&self, at: u32) -> u32 {
        self.inner.inner(at)
    }

    /// Where byte `at` of the text of the cell is in the document.
    pub(super) fn outer(&self, at: u32) -> u32 {
        self.inner.outer(at)
    }

    /// What `kept` has for text in a cell. The rest is for blocks.
    fn of_text(&self, kept: &Kept) -> Kept {
        Kept {
            formats: kept.formats,
            before: kept.before.clone(),
            after: kept.after.clone(),
            new_formula: kept.new_formula.map(|at| self.inner(at)),
            ..Kept::default()
        }
    }

    fn range(&self, range: ByteRange) -> ByteRange {
        ByteRange::new(self.inner.inner(range.start), self.inner.inner(range.end))
    }

    /// Puts `new` in place of `range`. A cell has one line, so line breaks become spaces. `None` for a space
    /// that Markdown cannot hold.
    #[must_use]
    pub fn insert(&self, range: ByteRange, new: &str, kept: &Kept) -> Option<Edited> {
        let edited = insert(
            self.spot(),
            self.range(range),
            &one_line(new),
            &self.of_text(kept),
        )?;
        self.write(edited)
    }

    /// Deletes the characters shown in `range`. `None` if the table has no form without them.
    #[must_use]
    pub fn delete(&self, range: ByteRange, kept: &Kept) -> Option<Edited> {
        self.write(delete(self.spot(), self.range(range), &self.of_text(kept)))
    }

    /// The Markdown of `range`, as [`source`] gives it.
    #[must_use]
    pub fn source(&self, range: ByteRange) -> String {
        source(self.spot(), self.range(range))
    }

    /// The formats of text typed at `caret`, as [`formats_at`] gives them.
    #[must_use]
    pub fn formats_at(&self, caret: u32, kept: &Kept) -> Formats {
        formats_at(self.spot(), self.inner.inner(caret), kept)
    }

    /// Whether `caret` is inside a word.
    #[must_use]
    pub fn has_word_at(&self, caret: u32) -> bool {
        has_word_at(&self.inner.text, &self.split, self.inner.inner(caret))
    }

    /// The state of the command for `format` with `range` selected, as [`format_state`] gives it.
    #[must_use]
    pub fn format_state(&self, range: ByteRange, format: Format) -> State {
        format_state(&self.inner.text, &self.split, self.range(range), format)
    }

    /// Gives `format` to the text in `range`, or takes it off.
    #[must_use]
    pub fn set_format(&self, range: ByteRange, format: Format) -> Option<Shifted> {
        let Spot { text, split, .. } = self.table;
        let mark = Near::new(text, split, format).mark_inside(self.table.piece);
        let near = Near::new(&self.inner.text, &self.split, format).or(mark);
        self.shifted(set_format_like(self.range(range), near)?)
    }

    /// The link that `range` is in, or the text there that can become one.
    #[must_use]
    pub fn link_at(&self, range: ByteRange) -> Option<LinkParts> {
        link_at(&self.inner.text, &self.split, self.range(range))
    }

    /// Makes `label` a link to `address`, as [`set_link`] does.
    #[must_use]
    pub fn set_link(&self, range: ByteRange, label: &str, address: &str) -> Option<Shifted> {
        let Spot { ending, .. } = self.table;
        let range = self.range(range);
        let (text, split) = (&self.inner.text, &self.split);
        self.shifted(set_link(text, ending, split, range, label, address)?)
    }

    /// An edit of the text of the cell, as one of the document.
    pub(super) fn write(&self, edited: Edited) -> Option<Edited> {
        let new = edited.kept.new_formula;
        let places = [edited.caret, new.unwrap_or(edited.caret)];
        let (made, [caret, place]) = self.written(&edited.made, places)?;
        Some(Edited {
            made,
            caret,
            kept: Kept {
                new_formula: new.map(|_| place),
                ..edited.kept
            },
        })
    }

    fn shifted(&self, shifted: Shifted) -> Option<Shifted> {
        let Shifted { edited, range } = shifted;
        let new = edited.kept.new_formula;
        let places = [range.start, range.end, new.unwrap_or(range.end)];
        let (made, [start, end, place]) = self.written(&edited.made, places)?;
        Some(Shifted {
            edited: Edited {
                made,
                caret: end,
                kept: Kept {
                    new_formula: new.map(|_| place),
                    ..edited.kept
                },
            },
            range: ByteRange::new(start, end),
        })
    }

    /// The change of the document for `made`, a change of the text of the cell, and where `places` in the new text
    /// are then. `None` if the table would not keep its cells.
    fn written<const N: usize>(
        &self,
        made: &Replacement,
        places: [u32; N],
    ) -> Option<(Replacement, [u32; N])> {
        let new = made.apply(&self.inner.text)?;
        let line = &self.grid.lines[Grid::line_of(self.cell.row)];
        let source = escaped(&new);
        let (row, start) = self.row_with(line, &source)?;
        let mut expected = line.texts(self.table.text);
        let count = expected.len().max(self.cell.column + 1);
        expected.resize(count, "");
        expected[self.cell.column] = source.trim_matches(SPACES);
        let is_whole = |row: &str, has_lead: bool| {
            GridLine::read(row, 0..row.len()).is(row, &expected, has_lead) && self.stands(row)
        };
        // The HTML that a letter before it made a row is HTML again without that, as below a paragraph.
        let is_bare = !line.has_lead && !line.has_trail && line.slots.len() == 1;
        let is_row = is_bare && self.cell.row > 0;
        let is_html = || is_row && made.text.is_empty() && self.is_html_alone(line, &row);
        // That reads the whole document, so a row that stays one does not ask for it.
        let (row, start) = if is_whole(&row, line.has_lead) || is_html() {
            (row, start)
        } else {
            // Without a `|` at its ends, a row is not always one.
            let shift = if line.has_lead { 0 } else { 2 };
            // A cell that the row lacked came with the `|` after it.
            let has_trail = line.has_trail || self.cell.column >= line.slots.len();
            let row = enclosed(&row, line.has_lead, has_trail);
            is_whole(&row, true).then_some((row, start + shift))?
        };
        let text = CellText::new(&source, ByteRange::new(0, source.len() as u32));
        // Spaces that are left before the text are no part of it.
        let own = GridLine::read(&row, 0..row.len()).contents[self.cell.column].clone();
        let places = places.map(|at| {
            let at = (start + text.outer(at) as usize).max(own.start);
            (line.start + if own.is_empty() { own.start } else { at }) as u32
        });
        Some((
            self.table.changed(line.start..line.stop, &row, 0).made,
            places,
        ))
    }

    /// The row `line` with `source` as the text of the cell, and where that starts in it. Cells that the row lacks
    /// up to this one come with it. `None` if nothing comes.
    fn row_with(&self, line: &GridLine, source: &str) -> Option<(String, usize)> {
        let text = self.table.text;
        let content = self.cell.content;
        let missing = (self.cell.column + 1).saturating_sub(line.slots.len());
        let (end, next, before, after) = if missing == 0 {
            let rest = &text[content.end as usize..line.stop];
            // The `|` after the cell is not text.
            let is_joined = source.ends_with('\\') && rest.starts_with('|');
            (
                content.start,
                content.end,
                String::new(),
                if is_joined { " " } else { "" },
            )
        } else if source.is_empty() {
            return None;
        } else {
            let pad = self.grid.pad(text, Grid::line_of(self.cell.row));
            let last = line.last as u32;
            let end = if line.has_trail {
                String::new()
            } else {
                [space_before_end(&text[line.start..line.last], pad), "|"].concat()
            };
            let empty = [pad, "|"].concat().repeat(missing - 1);
            let after = if space_before_end(source, pad).is_empty() {
                "|"
            } else {
                " |"
            };
            (last, last, [&end, &*empty, pad].concat(), after)
        };
        let mut row = [&text[line.start..end as usize], &before].concat();
        let start = row.len();
        row.extend([source, after, &text[next as usize..line.stop]]);
        Some((row, start))
    }

    /// Whether `row` in place of `line`, the one with the cell, is HTML that takes nothing but lines of the table without
    /// a `|`, and HTML right below it. The block after that stays what it is.
    fn is_html_alone(&self, line: &GridLine, row: &str) -> bool {
        let text = self.table.text;
        let table = self.table.piece();
        if !row.starts_with('<') || text[line.stop..table.content.end as usize].contains('|') {
            return false;
        }
        let made = self.table.changed(line.start..line.stop, row, 0).made;
        let Some(new) = made.apply(text) else {
            return false;
        };
        // Only the whole document tells what is taken: HTML can go on into the blocks below, some also after a blank line.
        let split = split(&new);
        let starts = |piece: &Piece| piece.range.start as usize <= line.start;
        let Some(own) = split.pieces.partition_point(starts).checked_sub(1) else {
            return false;
        };
        let html = &split.pieces[own];
        let old = &self.table.split.pieces[self.table.piece..];
        let rest = new.len() - html.range.end as usize;
        let is_end = |piece: &Piece| text.len() - piece.range.end as usize == rest;
        let Some(last) = old.iter().position(is_end) else {
            return false;
        };
        let kind = |piece: Option<&Piece>| piece.map(|piece| piece.kind);
        html.kind == PieceKind::Html
            && old[1..=last].iter().all(|piece| piece.kind == PieceKind::Html)
            // Below a table `<i>` is text, but below HTML it is HTML.
            && kind(old.get(last + 1)) == kind(split.pieces.get(own + 1))
            && !split.is_open_html(&new, own)
    }

    /// Whether `row` in place of the one with the cell is a row of the table.
    fn stands(&self, row: &str) -> bool {
        let text = self.table.text;
        if self.cell.row > 0 {
            return stands(row, None);
        }
        let dashes = &self.grid.lines[DASHES];
        is_header(self.table, row, &text[dashes.start..dashes.stop])
    }
}

/// `text` in one line.
fn one_line(text: &str) -> String {
    if !text.contains(is_break) {
        return text.to_owned();
    }
    let lines = text.split(is_break).map(|line| line.trim_matches(SPACES));
    let lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        " ".to_owned()
    } else {
        lines.join(" ")
    }
}

#[cfg(test)]
mod tests;
