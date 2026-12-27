//! The caret in the cells of a table: where it goes, and what the keys do there.

use nagira_core::newline::LineEnding;
use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_markdown::edit::{CellSpot, ChangedTable, Spot, TableEdit, change_table};
use nagira_markdown::{Cell, Grid, PieceKind};
use nagira_render::{Field, cell_field};

use super::draw::{Part, Target};
use super::keys::Press;
use super::selected::Selected;
use super::{Page, Where, has_letters};
use crate::document::Document;

/// A cell of the page: the piece that its table is, its row and its column.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CellPlace {
    pub(crate) piece: usize,
    pub(crate) row: usize,
    pub(crate) column: usize,
}

impl Page {
    /// The cells of a piece, if it is a table.
    pub(super) fn grid(&self, text: &str, piece: usize) -> Option<Grid> {
        Grid::of(text, self.split.pieces.get(piece)?)
    }

    pub(super) fn is_table(&self, piece: usize) -> bool {
        self.split.pieces[piece].kind == PieceKind::Table
    }

    /// The field for a cell.
    pub(super) fn field_of_cell(&self, text: &str, cell: Cell) -> Field {
        cell_field(text, cell.content, &self.split.definitions)
    }

    /// Whether the caret can be in a cell. As a block of images alone, one with nothing else has no text for it.
    pub(super) fn has_cell_text(&self, text: &str, cell: Cell) -> bool {
        let source = &text[cell.content.start as usize..cell.content.end as usize];
        // Most cells have no image, and need no parser to tell.
        !source.contains("![") || has_letters(&self.field_of_cell(text, cell))
    }

    /// The cells of a table that the caret can be in, in reading order.
    pub(super) fn cells<'a>(
        &'a self,
        text: &'a str,
        grid: &'a Grid,
    ) -> impl DoubleEndedIterator<Item = Cell> + 'a {
        grid.cells().filter(|cell| self.has_cell_text(text, *cell))
    }

    /// The cell of a table that `caret` is in. One that an edit leaves with an image alone keeps the caret.
    pub(super) fn cell_around(&self, text: &str, piece: usize, caret: u32) -> Option<CellPlace> {
        let cell = self.grid(text, piece)?.cell_at(caret)?;
        Some(place_of(piece, cell))
    }

    /// Whether the caret can come to the cell at a place.
    pub(super) fn can_enter(&self, text: &str, place: CellPlace) -> bool {
        let grid = self.grid(text, place.piece);
        let cell = grid.and_then(|grid| grid.cell(place.row, place.column));
        cell.is_some_and(|cell| self.has_cell_text(text, cell))
    }

    /// Whether a table shows its cells as fields: the caret can be in one, or is.
    pub(super) fn has_cells(&self, text: &str, piece: usize) -> bool {
        let is_own = |own: CellPlace| own.piece == piece;
        self.is_table(piece)
            && (matches!(self.active.place, Where::Cell(own) if is_own(own))
                || self.has_field(text, piece))
    }

    /// The cell at a place, with the spaces before `caret` if that is in it.
    pub(super) fn cell_with(&self, text: &str, place: CellPlace, caret: u32) -> Option<Cell> {
        let grid = self.grid(text, place.piece)?;
        let is_own = |cell: &Cell| (cell.row, cell.column) == (place.row, place.column);
        let own = grid.cell_at(caret).filter(is_own);
        own.or_else(|| grid.cell(place.row, place.column))
    }

    /// Whether `made` changed the line of dashes of a table, and text goes on there at `caret`.
    pub(super) fn writes_dashes(
        &self,
        text: &str,
        piece: usize,
        made: &Replacement,
        caret: u32,
    ) -> bool {
        let grid = self.grid(text, piece);
        grid.is_some_and(|grid| grid.is_in_dashes(made.range.start) && grid.is_in_dashes(caret))
    }

    /// The first cell of a table from `caret` on.
    pub(super) fn cell_after(
        &self,
        text: &str,
        piece: usize,
        caret: u32,
    ) -> Option<(CellPlace, u32)> {
        let grid = self.grid(text, piece)?;
        let cell = self
            .cells(text, &grid)
            .find(|cell| cell.content.start >= caret)?;
        Some((place_of(piece, cell), cell.content.start))
    }

    /// The cell with the caret, unless something is selected outside of it.
    pub(super) fn active_cell(&self) -> Option<CellPlace> {
        match self.active.place {
            Where::Cell(place) if self.selected.is_none() => Some(place),
            _ => None,
        }
    }

    /// What `act` makes of the cell with the caret.
    pub(super) fn on_cell<T>(
        &self,
        text: &str,
        ending: LineEnding,
        act: impl FnOnce(&CellSpot<'_>) -> T,
    ) -> Option<T> {
        let Where::Cell(place) = self.active.place else {
            return None;
        };
        let at = self.table_spot(text, ending, place.piece)?;
        let grid = self.grid(text, place.piece)?;
        let start = self.active.start;
        let cell = Cell {
            row: place.row,
            column: place.column,
            content: ByteRange::new(start, start + self.active.field.text.len() as u32),
        };
        Some(act(&CellSpot::new(at, &grid, cell)))
    }

    fn table_spot<'a>(
        &'a self,
        text: &'a str,
        ending: LineEnding,
        piece: usize,
    ) -> Option<Spot<'a>> {
        let at = self.spot(text, piece)?;
        Some(Spot { ending, ..at })
    }

    /// Changes the rows or columns of the table at `place`, and goes to the cell that this gives.
    pub(super) fn change_cells(&mut self, doc: &mut Document, place: CellPlace, edit: TableEdit) {
        let changed = self.changed_table(doc.text(), doc.ending(), place, edit);
        let Some(ChangedTable {
            edited,
            row,
            column,
        }) = changed
        else {
            return;
        };
        self.make(doc, Some(edited));
        let target = CellPlace {
            row,
            column,
            ..place
        };
        self.go_to_cell(doc.text(), target, true);
    }

    fn changed_table(
        &self,
        text: &str,
        ending: LineEnding,
        place: CellPlace,
        edit: TableEdit,
    ) -> Option<ChangedTable> {
        let at = self.table_spot(text, ending, place.piece)?;
        let grid = self.grid(text, place.piece)?;
        let cell = grid.cell(place.row, place.column)?;
        change_table(at, &grid, cell, edit)
    }

    /// Goes to the start or the end of a cell.
    pub(super) fn go_to_cell(&mut self, text: &str, place: CellPlace, at_start: bool) {
        let grid = self.grid(text, place.piece);
        let Some(cell) = grid.and_then(|grid| grid.cell(place.row, place.column)) else {
            return;
        };
        let ByteRange { start, end } = cell.content;
        self.go_to(text, Where::Cell(place), if at_start { start } else { end });
    }

    /// Goes back to the block or cell that had the caret before an edit of what is selected over it.
    pub(super) fn go_back_to(&mut self, text: &str, place: Where) {
        // The start of the text of code is not in its tag.
        if let Where::Language(piece) = place
            && let Some(info) = self.info(text, piece)
        {
            self.go_to(text, place, info.start);
            return;
        }
        match place {
            Where::Cell(cell) if self.grid(text, cell.piece).is_some() => {
                self.go_to_cell(text, cell, true);
            }
            _ => {
                let piece = place.field_piece();
                if let Some(piece) = piece.and_then(|piece| self.split.pieces.get(piece)) {
                    self.set_caret(text, piece.content.start);
                }
            }
        }
    }

    /// Puts the caret at `caret` in the field `target`.
    pub(super) fn go_to_target(&mut self, text: &str, target: Target, caret: u32) {
        match self.place_of_cell(text, target) {
            Some(place) => self.go_to(text, Where::Cell(place), caret),
            None => self.set_caret(text, caret),
        }
    }

    /// The cell that `target` shows, if the table still has it.
    fn place_of_cell(&self, text: &str, target: Target) -> Option<CellPlace> {
        let Part::Cell { row, column } = target.part else {
            return None;
        };
        let piece = self.ids.iter().position(|id| *id == target.id)?;
        self.grid(text, piece)?.cell(row, column)?;
        Some(CellPlace { piece, row, column })
    }

    /// The cells in the row of the one that `target` shows.
    pub(super) fn row_of(&self, text: &str, target: Target) -> Vec<Target> {
        let place = self.place_of_cell(text, target);
        let grid = place.and_then(|place| Some((place, self.grid(text, place.piece)?)));
        grid.map_or_else(Vec::new, |(place, grid)| {
            let columns = 0..grid.columns();
            columns
                .map(|column| CellPlace { column, ..place }.target(target.id))
                .collect()
        })
    }

    /// The first or last cell of a table that the caret can be in.
    pub(super) fn end_cell(&self, text: &str, piece: usize, is_first: bool) -> Option<CellPlace> {
        let grid = self.grid(text, piece)?;
        let mut cells = self.cells(text, &grid);
        let cell = if is_first {
            cells.next()
        } else {
            cells.next_back()
        };
        Some(place_of(piece, cell?))
    }

    /// The nearest cell after or before the one with the caret, in reading order.
    pub(super) fn next_cell(&self, text: &str, forward: bool) -> Option<CellPlace> {
        let own = self.active_cell()?;
        let grid = self.grid(text, own.piece)?;
        let here = (own.row, own.column);
        let place = |cell: &Cell| (cell.row, cell.column);
        let mut cells = self.cells(text, &grid);
        let cell = if forward {
            cells.find(|cell| place(cell) > here)
        } else {
            cells.rfind(|cell| place(cell) < here)
        };
        Some(place_of(own.piece, cell?))
    }

    /// The nearest cell below or above the one with the caret.
    pub(super) fn cell_in_column(&self, text: &str, down: bool) -> Option<CellPlace> {
        let own = self.active_cell()?;
        let grid = self.grid(text, own.piece)?;
        let has_text = |row: &usize| {
            let cell = grid.cell(*row, own.column);
            cell.is_some_and(|cell| self.has_cell_text(text, cell))
        };
        let row = if down {
            (own.row + 1..grid.rows()).find(has_text)
        } else {
            (0..own.row).rev().find(has_text)
        };
        Some(CellPlace { row: row?, ..own })
    }

    /// Makes what a key does in the cell with the caret.
    pub(super) fn press_in_cell(&mut self, doc: &mut Document, own: CellPlace, press: Press) {
        let text = doc.text();
        match press {
            Press::Indent => match self.next_cell(text, true) {
                Some(next) => self.go_to_cell(text, next, false),
                None => self.add_row(doc, own),
            },
            Press::Unindent => {
                if let Some(next) = self.next_cell(text, false) {
                    self.go_to_cell(text, next, false);
                }
            }
            Press::Enter => match self.cell_in_column(text, true) {
                Some(next) => self.go_to_cell(text, next, false),
                None => self.go_below(text, own.piece),
            },
            Press::HardBreak | Press::Backspace | Press::Delete => {}
        }
    }

    /// Puts a row at the end of the table, with the caret in its first cell.
    fn add_row(&mut self, doc: &mut Document, own: CellPlace) {
        let Some(grid) = self.grid(doc.text(), own.piece) else {
            return;
        };
        let last = CellPlace {
            row: grid.rows() - 1,
            column: 0,
            ..own
        };
        self.change_cells(doc, last, TableEdit::RowBelow);
    }

    /// Goes to a row below a block, where nothing is written yet.
    pub(super) fn go_below(&mut self, text: &str, piece: usize) {
        if let Some(block) = self.bounds(text, piece) {
            self.go_to(text, Where::Below(piece), block.end);
        }
    }

    /// Selects as [`Page::select`] does, with whole tables and formulas.
    pub(super) fn select_whole(&mut self, text: &str, selected: Selected) {
        self.select(text, self.with_whole_tables(text, selected));
    }

    /// `selected`, with all of a table where it leaves a cell, and with all of a formula that it touches. It has
    /// to be asked before the caret goes out of the cell that the selection starts in.
    pub(super) fn with_whole_tables(&self, text: &str, selected: Selected) -> Selected {
        let selected = self.with_start_block(text, selected);
        let range = selected.range();
        let active = self.active.place.piece();
        let is_inside = range.is_empty()
            || self.cell_of_range(text, range).is_some()
            || active.is_some_and(|piece| self.is_in_language(text, piece, range));
        let whole = if is_inside {
            range
        } else {
            let start = self.table_edge(text, range.start, false);
            let end = self.table_edge(text, range.end, true);
            let own = self.table_of_anchor(text, selected.anchor);
            own.map_or(ByteRange::new(start, end), |own| {
                ByteRange::new(start.min(own.start), end.max(own.end))
            })
        };
        let is_backward = selected.caret < selected.anchor;
        Selected {
            anchor: if is_backward { whole.end } else { whole.start },
            caret: if is_backward { whole.start } else { whole.end },
        }
    }

    /// The cell that all of `range` is in.
    pub(super) fn cell_of_range(&self, text: &str, range: ByteRange) -> Option<CellPlace> {
        let piece = self.piece_before(range.start)?;
        let first = self.cell_around(text, piece, range.start)?;
        (self.cell_around(text, piece, range.end) == Some(first)).then_some(first)
    }

    /// The table with the caret, if a selection from `anchor` starts in its cell. That can be right at the edge of
    /// the table, and then the place alone does not tell.
    fn table_of_anchor(&self, text: &str, anchor: u32) -> Option<ByteRange> {
        let Where::Cell(own) = self.active.place else {
            return None;
        };
        let start = self.active.start;
        let end = start + self.active.field.text.len() as u32;
        let table = self.bounds(text, own.piece)?;
        (start <= anchor && anchor <= end).then_some(table)
    }

    /// The end or start of the table or formula that `at` is inside of, or `at` elsewhere. An end in the empty item above
    /// a formula takes nothing of it.
    fn table_edge(&self, text: &str, at: u32, is_end: bool) -> u32 {
        let whole = self
            .piece_before(at)
            .filter(|piece| self.is_whole(text, *piece));
        match whole.and_then(|piece| self.bounds(text, piece)) {
            Some(block) if block.start < at && at < block.end => {
                if is_end && whole.is_some_and(|piece| self.is_above_fence(text, piece, at)) {
                    at
                } else if is_end {
                    block.end
                } else {
                    block.start
                }
            }
            _ => at,
        }
    }

    /// The last piece that starts at `at` or before it.
    fn piece_before(&self, at: u32) -> Option<usize> {
        let starts = |piece: &nagira_markdown::Piece| piece.range.start <= at;
        self.split.pieces.partition_point(starts).checked_sub(1)
    }

    /// Selects all of the table when the selection leaves the cell with the caret, or all of the drawn block with it.
    /// Returns whether it did.
    pub(super) fn select_table(&mut self, text: &str, forward: bool) -> bool {
        let cell = self.active_cell();
        let table = cell.and_then(|own| self.bounds(text, own.piece));
        let Some(ByteRange { start, end }) = table.or_else(|| self.own_bounds(text)) else {
            return false;
        };
        self.select(
            text,
            Selected {
                anchor: if forward { start } else { end },
                caret: if forward { end } else { start },
            },
        );
        true
    }

    /// Takes back the end of a selection that was started with a whole table or drawn block: first to that, and from
    /// there to a cell or onto the block. Returns whether it did.
    pub(super) fn back_to_table(&mut self, text: &str, forward: bool) -> bool {
        let Some(selected) = self.selected else {
            return false;
        };
        let is_growing = forward == (selected.caret > selected.anchor);
        if is_growing {
            return false;
        }
        let next = self.next_text(text, forward, true);
        let is_past = |piece: usize| next.is_none_or(|next| (next > piece) == forward);
        let own = self.piece_before(selected.anchor);
        // From an item just emptied it goes back to that, and not over the block that is left in the item.
        if own.is_some_and(|own| self.is_above_fence(text, own, selected.anchor) && is_past(own)) {
            self.set_caret(text, selected.anchor);
            return true;
        }
        let Some((table, far)) = self.table_from(text, selected) else {
            return false;
        };
        if selected.caret == far {
            if self.active.place.piece() == Some(table) {
                self.selected = None;
            } else {
                self.go_into(text, table, forward);
            }
            return true;
        }
        let is_past = is_past(table);
        if is_past {
            self.select(
                text,
                Selected {
                    caret: far,
                    ..selected
                },
            );
        }
        is_past
    }

    /// The table or drawn block that a selection was started with, and its other end.
    fn table_from(&self, text: &str, selected: Selected) -> Option<(usize, u32)> {
        let Selected { anchor, caret } = selected;
        let starts = |piece: &nagira_markdown::Piece| piece.range.start < anchor;
        let table = if caret > anchor {
            self.piece_before(anchor)?
        } else {
            self.split.pieces.partition_point(starts).checked_sub(1)?
        };
        let block = self
            .bounds(text, table)
            .filter(|_| self.is_whole(text, table))?;
        let (near, far) = if caret > anchor {
            (block.start, block.end)
        } else {
            (block.end, block.start)
        };
        (near == anchor).then_some((table, far))
    }
}

/// The place of a cell of the table at `piece`.
pub(super) fn place_of(piece: usize, cell: Cell) -> CellPlace {
    CellPlace {
        piece,
        row: cell.row,
        column: cell.column,
    }
}

impl CellPlace {
    /// The field that shows the cell in the row with this id.
    pub(super) fn target(self, id: BlockId) -> Target {
        Target {
            id,
            part: Part::Cell {
                row: self.row,
                column: self.column,
            },
        }
    }
}

#[cfg(test)]
mod edge_tests;

#[cfg(test)]
mod random_tests;

#[cfg(test)]
pub(super) mod tests;
