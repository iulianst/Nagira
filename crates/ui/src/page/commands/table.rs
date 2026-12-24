//! What the commands do with a table: they insert one, change its rows and columns, and delete it.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::PieceKind;
use nagira_markdown::edit::{Edited, NEW_TABLE, TableEdit};

use super::Command;
use crate::document::Document;
use crate::page::cells::CellPlace;
use crate::page::selected::Selected;
use crate::page::{Page, Where};

impl Page {
    /// Whether a command for tables would change something.
    pub(super) fn can_change_table(&self, text: &str, command: Command) -> bool {
        match command {
            Command::InsertTable => self.own_table(text).is_none() && !self.kept.is_in_block,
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
                    self.select(Selected {
                        anchor: table.start,
                        caret: table.end,
                    });
                    self.delete_selected(doc);
                }
            }
            Command::Table(edit) => self.change_cells(doc, edit),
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

    fn change_cells(&mut self, doc: &mut Document, edit: TableEdit) {
        let own = self.active_cell();
        let edited = own.and_then(|own| self.table_edit(doc.text(), doc.ending(), own, edit));
        if edited.is_some() {
            self.make(doc, edited);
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

    fn new_table(&self, text: &str, ending: LineEnding) -> Option<Edited> {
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
            Where::Language(_) | Where::After(_) | Where::Cell(_) => false,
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
