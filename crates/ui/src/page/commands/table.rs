//! What the commands do with a table: they insert one, change its rows and columns, and delete it.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::PieceKind;
use nagira_markdown::edit::{Edited, NEW_TABLE};

use super::Command;
use crate::document::Document;
use crate::page::cells::CellPlace;
use crate::page::selected::Selected;
use crate::page::{Page, Where};

impl Page {
    /// Whether a command for tables would change something.
    pub(super) fn can_change_table(&self, text: &str, command: Command) -> bool {
        match command {
            Command::InsertTable => self.can_insert_table(text),
            Command::DeleteTable => self.own_table(text).is_some(),
            Command::Table(edit) => self.active_cell().is_some_and(|own| {
                let grid = self.grid(text, own.piece);
                let cell = grid.and_then(|grid| Some((grid.cell(own.row, own.column)?, grid)));
                cell.is_some_and(|(cell, grid)| edit.can_apply(&grid, cell))
            }),
            _ => false,
        }
    }

    /// Does a command for tables.
    pub(super) fn change_table(&mut self, doc: &mut Document, command: Command) {
        match command {
            Command::InsertTable => self.insert_table(doc),
            Command::DeleteTable => {
                if let Some(table) = self.own_table(doc.text()) {
                    self.select(
                        doc.text(),
                        Selected {
                            anchor: table.start,
                            caret: table.end,
                        },
                    );
                    self.delete_selected(doc);
                }
            }
            Command::Table(edit) => {
                if let Some(own) = self.active_cell() {
                    self.change_cells(doc, own, edit);
                }
            }
            _ => {}
        }
    }

    /// The table with the caret, unless something outside of it is selected.
    fn own_table(&self, text: &str) -> Option<ByteRange> {
        let Where::Cell(CellPlace { piece, .. }) = self.active.place else {
            return None;
        };
        let table = self.bounds(text, piece)?;
        let is_inside = |range: ByteRange| table.start <= range.start && range.end <= table.end;
        let selected = self.selected.map(Selected::range);
        selected.is_none_or(is_inside).then_some(table)
    }

    fn can_insert_table(&self, text: &str) -> bool {
        if self.own_table(text).is_some() || self.kept.is_in_block {
            return false;
        }
        // To try it copies the text, so that is only for the places where a table may not be one.
        !self.may_swallow_table(text) || self.new_table(text, LineEnding::Lf).is_some()
    }

    /// Whether a table where the caret is can become text of what is there: open code or HTML, an empty
    /// task, an item with no space after its marker, or an empty line with the indent of code.
    fn may_swallow_table(&self, text: &str) -> bool {
        let place = self.active.place;
        let Some(piece) = place.piece() else {
            return matches!(place, Where::New(_) | Where::Row);
        };
        match &self.split.pieces[piece].kind {
            PieceKind::Code(Some(fence)) => !fence.closed,
            PieceKind::Html => self.split.is_open_html(text, piece),
            PieceKind::Empty => true,
            _ => false,
        }
    }

    /// Puts an empty table in the empty row with the caret, or below the block with it. The caret goes to its first
    /// cell.
    fn insert_table(&mut self, doc: &mut Document) {
        let Some(edited) = self.new_table(doc.text(), doc.ending()) else {
            return;
        };
        self.make(doc, Some(edited));
        let table = self.active.place.piece();
        if let Some(table) = table.filter(|table| self.is_table(*table)) {
            self.go_into(doc.text(), table, true);
        }
    }

    /// The edit that writes the table. `None` where it would not be one.
    fn new_table(&self, text: &str, ending: LineEnding) -> Option<Edited> {
        let edited = self.table_source(text, ending)?;
        let after = edited.made.apply(text)?;
        let mut page = self.clone();
        page.update(&after, &edited.made, edited.caret);
        let own = page.active.place.piece();
        let grid = own.and_then(|own| page.grid(&after, own))?;
        // After a marker without a space, its lines can be rows of the table above.
        ((grid.rows(), grid.columns()) == (3, 3)).then_some(edited)
    }

    fn table_source(&self, text: &str, ending: LineEnding) -> Option<Edited> {
        let write = |page: &Self, text: &str, caret| {
            page.edited(text, ending, ByteRange::new(caret, caret), NEW_TABLE)
        };
        let is_free = match self.active.place {
            Where::Row => true,
            Where::Piece(piece) => {
                let piece = &self.split.pieces[piece];
                piece.kind == PieceKind::Empty && piece.content.is_empty()
            }
            Where::New(_) | Where::Below(_) | Where::End => {
                return self.in_new_row(text, ending, write);
            }
            Where::Language(_)
            | Where::After(_)
            | Where::Cell(_)
            | Where::On(_)
            | Where::Part(_) => false,
        };
        if is_free {
            return write(self, text, self.caret());
        }
        // Code can be several pieces.
        let own = self.active.place.piece()?;
        let last = (own..self.split.pieces.len()).find(|piece| !self.goes_on(*piece))?;
        let mut page = self.clone();
        page.go_below(text, last);
        page.in_new_row(text, ending, write)
    }
}

#[cfg(test)]
mod tests;
