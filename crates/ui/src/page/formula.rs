//! The formula that is open. A field of its own has its TeX, in the panel below it. The page keeps its caret inside the
//! formula meanwhile, and the paragraph shows the picture. Any other move of the caret of the page, and any other edit,
//! closes the formula.

pub(super) mod draw_keys;
pub(super) mod drawing;
pub(super) mod keys;
mod line;
mod places;
mod typing;

use std::ops::Range;

pub(super) use line::note_in_panel;
use nagira_core::newline::LineEnding;
use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_i18n::Message;
use nagira_markdown::edit::{FormulaSpot, Spot};
use nagira_markdown::tex::Place;
use nagira_markdown::{Grid, PieceKind, Signs, Split};
use nagira_render::math_row;
use rune::tok::Theme;
use rune::{El, TextEdit};

use super::cells::CellPlace;
use super::draw::Target;
use super::pictures::{formula_around, formulas};
use super::{Active, Page, Where, fresh};
use crate::State;
use crate::math::{Around, Key};
use crate::style::body_font;

use self::drawing::Drawing;

/// Which formula of the page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct FormulaPlace {
    piece: usize,
    cell: Option<CellPlace>,
    /// How many formulas are before it in its paragraph or cell. A `math` block has one.
    index: usize,
}

/// The formula that is open.
#[derive(Clone, Debug)]
pub(super) struct Open {
    /// For the key of its field.
    id: BlockId,
    place: FormulaPlace,
    /// The signs it had when it was opened. They come back as soon as they work again. A `math` block has none.
    first: Option<Signs>,
    /// The TeX that the document has. The field is ahead of it while something waits.
    written: String,
    edit: TextEdit,
    /// The text of the field when it was looked at last, and what was selected: where that was started, and the caret.
    seen: String,
    selected: (usize, usize),
    /// Why the last edit was not made.
    note: Option<Message>,
    /// Set once all of its TeX is deleted. The document has nothing of it then, and what is typed makes it again.
    gone: Option<Gone>,
    line: Line,
    /// Where it was clicked in the window, until it is decided whether the caret can be in the drawing.
    clicked: Option<[f32; 2]>,
}

/// Where the caret of the open formula is.
#[derive(Clone, Debug)]
enum Line {
    /// In the TeX, until it is known whether it can be in the drawing.
    Undecided,
    /// All that was in the drawing is deleted. What is typed goes into a drawing again.
    Emptied,
    /// In the TeX, in the panel. It stays there until the formula is closed.
    Tex,
    Drawing(Box<Drawing>),
}

/// How a formula was taken out of the document.
#[derive(Clone, Debug)]
struct Gone {
    /// What brings it back.
    back: Replacement,
    /// Whether it can have several lines.
    has_lines: bool,
}

impl Open {
    fn new(id: BlockId, place: FormulaPlace, spot: &FormulaSpot<'_>) -> Self {
        let mut open = Self {
            id,
            place,
            first: spot.signs(),
            written: String::new(),
            edit: TextEdit::default(),
            seen: String::new(),
            selected: (0, 0),
            note: None,
            gone: None,
            line: Line::Undecided,
            clicked: None,
        };
        spot.tex().clone_into(&mut open.written);
        open.show(spot.tex(), (0, 0));
        open
    }

    /// Shows `tex` in the field, with this selection.
    fn show(&mut self, tex: &str, (anchor, caret): (usize, usize)) {
        let near = |at: usize| tex.floor_char_boundary(at);
        self.edit = TextEdit::new(tex);
        self.edit.set_selection(near(anchor), near(caret));
        self.edit.focused = true;
        self.see();
        self.follow_line();
    }

    /// Notes what the field has now.
    fn see(&mut self) {
        self.edit.text.clone_into(&mut self.seen);
        self.selected = (self.edit.anchor, self.edit.focus);
    }

    /// Whether the field has something that the document does not have yet.
    fn waits(&self) -> bool {
        self.edit.text != self.written
    }

    fn selection(&self) -> Range<usize> {
        let (start, end) = self.edit.range();
        start..end
    }

    pub(super) fn key(&self) -> String {
        format!("tex-{}", self.id)
    }
}

impl Page {
    pub(super) fn is_formula_open(&self) -> bool {
        self.open.is_some()
    }

    /// The field of the open formula.
    pub(super) fn open_edit(&self) -> Option<&TextEdit> {
        self.open.as_ref().map(|open| &open.edit)
    }

    /// The field that has the keyboard, or would have it: the one of the open formula, or the one with the caret.
    pub(super) fn own_edit(&mut self) -> &mut TextEdit {
        match &mut self.open {
            Some(open) => &mut open.edit,
            None => &mut self.active.edit,
        }
    }

    /// Opens a formula with the caret at byte `at` of its TeX. Returns whether it is there.
    fn open_formula(&mut self, text: &str, place: FormulaPlace, at: usize) -> bool {
        let id = fresh(&mut self.last_id);
        let made = self.on_formula(text, LineEnding::Lf, place, |spot| {
            let mut open = Open::new(id, place, spot);
            open.show(spot.tex(), (at, at));
            let caret = spot.place(open.edit.focus);
            (open, caret)
        });
        let Some((open, caret)) = made else {
            return false;
        };
        self.set_caret(text, caret);
        self.keep_open(open);
        true
    }

    /// The formula goes on being open, after an edit or a move of the caret that would close it.
    fn keep_open(&mut self, open: Open) {
        self.active.edit.focused = false;
        self.open = Some(open);
        self.show_panel();
        // The row of the formula shows that it is open.
        self.revision += 1;
    }

    /// The panel has the TeX, or only a note while the caret is in the drawing.
    fn show_panel(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        self.float.inner = match open.line {
            Line::Drawing(_) => open.note.map(|_| line::note as fn(&State, &Theme) -> El),
            Line::Undecided | Line::Emptied | Line::Tex => Some(line::tex_line),
        };
    }

    /// Closes the formula, if one is open. The caret stays inside it, and what waits is gone.
    pub(super) fn drop_formula(&mut self) -> Option<Open> {
        let open = self.open.take()?;
        self.active.edit.focused |= open.edit.focused;
        self.float.inner = None;
        self.revision += 1;
        Some(open)
    }

    /// Closes the open formula and puts the caret behind it, or before it. In a `math` block, it is on the block then. One
    /// that is gone leaves the caret where it was.
    fn close_formula(&mut self, text: &str, forward: bool) {
        let Some(open) = self.drop_formula() else {
            return;
        };
        if open.gone.is_none() {
            self.leave_place(text, open.place, forward);
        }
    }

    /// The formula that the caret is inside of, if it is in text and not open.
    fn closed_at_caret(&self) -> Option<FormulaPlace> {
        let Active { origin, field, .. } = &self.active;
        let at = origin.byte(self.caret(), field.text.len())?;
        let is_free = self.open.is_none() && self.ends().range().is_empty();
        let range = formula_around(field, at).filter(|_| is_free)?;
        self.place_in_active(&range)
    }

    pub(super) fn is_in_closed(&self) -> bool {
        self.closed_at_caret().is_some()
    }

    /// Puts a caret that is inside a formula which is not open to the side of it where it is seen.
    pub(crate) fn leave_closed(&mut self, text: &str) {
        if let Some(place) = self.closed_at_caret() {
            let seen = self.active.origin.place(self.active.edit.focus);
            self.leave_place(text, place, seen > Some(self.caret()));
        }
    }

    fn leave_place(&mut self, text: &str, place: FormulaPlace, forward: bool) {
        let caret = self.on_formula(text, LineEnding::Lf, place, |spot| {
            let range = spot.range();
            if forward { range.end } else { range.start }
        });
        if let Some(caret) = caret {
            match place.cell {
                Some(cell) => self.go_to(text, Where::Cell(cell), caret),
                None => self.set_caret(text, caret),
            }
        }
    }

    fn on_formula<T>(
        &self,
        text: &str,
        ending: LineEnding,
        place: FormulaPlace,
        act: impl FnOnce(&FormulaSpot<'_>) -> T,
    ) -> Option<T> {
        on_formula(text, ending, &self.split, place, act)
    }

    /// The formula that `caret` is inside of, or the `math` block that it is in.
    fn formula_at(&self, text: &str, caret: u32) -> Option<FormulaPlace> {
        let place = self.place_of(text, caret);
        let (piece, cell) = match place {
            Where::On(piece) => {
                return Some(FormulaPlace {
                    piece,
                    cell: None,
                    index: 0,
                });
            }
            Where::Piece(piece) => (piece, None),
            Where::Cell(cell) => (cell.piece, Some(cell)),
            _ => return None,
        };
        if matches!(self.split.pieces[piece].kind, PieceKind::Code(_)) {
            return None;
        }
        let (origin, field) = self.field_at(text, place, caret);
        let at = origin.byte(caret, field.text.len())?;
        let mut all = formulas(&field);
        let index = all.position(|formula| formula.range.start < at && at < formula.range.end)?;
        Some(FormulaPlace { piece, cell, index })
    }

    /// Opens the formula with this `range` of the field that was clicked, which has the caret by now.
    pub(super) fn open_clicked(&mut self, text: &str, target: Target, range: &Range<usize>) {
        if target != self.active_target() {
            return;
        }
        if let Some(place) = self.place_in_active(range) {
            self.open_formula(text, place, usize::MAX);
        }
    }

    /// The formula with this `range` of the field with the caret.
    fn place_in_active(&self, range: &Range<usize>) -> Option<FormulaPlace> {
        let (piece, cell) = match self.active.place {
            Where::Piece(piece) => (piece, None),
            Where::Cell(cell) => (cell.piece, Some(cell)),
            _ => return None,
        };
        let mut all = formulas(&self.active.field);
        let index = all.position(|formula| formula.range == *range)?;
        Some(FormulaPlace { piece, cell, index })
    }

    /// Opens the formula that is all that is selected, or the `math` block with the caret. Returns whether there is one.
    pub(super) fn open_selected(&mut self, text: &str) -> bool {
        if let Some(piece) = self.own_drawn() {
            let place = FormulaPlace {
                piece,
                cell: None,
                index: 0,
            };
            return self.open_formula(text, place, usize::MAX);
        }
        let (start, end) = self.active.edit.range();
        let place = self
            .place_in_active(&(start..end))
            .filter(|_| self.selected.is_none());
        place.is_some_and(|place| self.open_formula(text, place, usize::MAX))
    }

    /// Opens the formula that the caret is in, as after the file was read again.
    pub(crate) fn open_at_caret(&mut self, text: &str) {
        if let Some(place) = self.formula_at(text, self.caret()) {
            let caret = self.caret();
            let at = self.on_formula(text, LineEnding::Lf, place, |spot| spot.at(caret));
            self.open_formula(text, place, at.unwrap_or_default());
        }
    }

    /// What is selected of the TeX, unless the formula is gone: where that was started, and the caret.
    pub(super) fn selected_in_tex(&self) -> Option<(usize, usize)> {
        let open = self.open.as_ref().filter(|open| open.gone.is_none());
        open.map(|open| open.selected)
    }

    /// Where the caret is in the drawing of the open formula. Its byte alone does not say the box.
    pub(super) fn place_in_tex(&self) -> Option<Place> {
        self.drawing().map(|drawing| drawing.place)
    }

    /// Why the last edit of the open formula was not made.
    pub(super) fn formula_note(&self) -> Option<Message> {
        self.open.as_ref()?.note
    }

    /// Whether the caret is in a formula that is open and in the document.
    pub(crate) fn is_in_open(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.gone.is_none())
    }

    /// Which formula of the field with the caret is open, and where it is there, to show it.
    pub(super) fn open_range(&self) -> Option<(usize, Range<usize>)> {
        let open = self.open.as_ref().filter(|open| open.gone.is_none())?;
        let index = open.place.index;
        let formula = formulas(&self.active.field).nth(index)?;
        Some((index, formula.range))
    }

    /// The open formula, for its drawing.
    pub(super) fn open_key(&self, text: &str) -> Option<(BlockId, Key)> {
        let open = self.open.as_ref().filter(|open| open.gone.is_none())?;
        let key = if let Where::On(piece) = self.active.place {
            let row = math_row(text, &self.split.pieces[piece]);
            let math = row.math.first()?;
            let around = Around {
                size: body_font(1.0).size,
                is_quoted: self.is_quoted(piece),
            };
            Key::new(&math.tex, math.is_display, around, false)
        } else {
            let formula = formulas(&self.active.field).nth(open.place.index)?;
            formula.key(self.around_active())
        };
        Some((open.id, key.with_places(open.drawing().is_some())))
    }

    /// Whether the open formula is the `math` block with this content.
    pub(crate) fn is_open_at(&self, content: ByteRange) -> bool {
        let piece = self.own_drawn().filter(|_| self.open.is_some());
        piece.is_some_and(|piece| self.split.pieces[piece].content == content)
    }

    /// Whether the panel belongs to this piece. With the caret in a row above or below it, the panel belongs to that row.
    pub(super) fn is_open_in(&self, piece: usize) -> bool {
        self.open.is_some() && self.active.place.field_piece() == Some(piece)
    }
}

/// Does `act` with a formula of `text`, if it is there.
fn on_formula<T>(
    text: &str,
    ending: LineEnding,
    split: &Split,
    place: FormulaPlace,
    act: impl FnOnce(&FormulaSpot<'_>) -> T,
) -> Option<T> {
    let piece = split.pieces.get(place.piece)?;
    let at = Spot {
        text,
        ending,
        split,
        piece: place.piece,
    };
    let Some(CellPlace { row, column, .. }) = place.cell else {
        return FormulaSpot::new(at, None, place.index).map(|spot| act(&spot));
    };
    let grid = Grid::of(text, piece)?;
    let cell = grid.cell(row, column)?;
    FormulaSpot::new(at, Some((&grid, cell)), place.index).map(|spot| act(&spot))
}

#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
