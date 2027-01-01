//! The page of Edit mode: the shown document cut into pieces, each drawn as a field, and the caret.
//! Only the piece with the caret is writable. The text itself is the document's.

mod cells;
mod code;
mod commands;
mod composed;
pub(crate) mod diagram;
pub(crate) mod draw;
mod fence;
pub(crate) mod float;
mod formula;
mod held;
mod input;
mod keys;
mod left;
mod menu;
pub(crate) mod mouse;
mod on_block;
mod origin;
mod pictures;
mod pressed;
mod quotes;
mod reading;
mod replaced;
mod row;
mod selected;
mod tag;
mod vertical;

use crate::document::undo::Stop;
use cells::CellPlace;
use commands::Known;
use diagram::{PartPlace, PartState, PartText};
use draw::{Part, Target};
use fence::Line;
use float::Float;
use formula::Open;
use left::Left;
use mouse::Mouse;
use nagira_core::newline::LineEnding;
use nagira_core::replacement::is_inside_crlf;
use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_markdown::edit::{Backslashes, Kept, Spot};
use nagira_markdown::{Piece, PieceKind, Place, Split, split};
use nagira_render::{Field, Unit, UnitKind, field};
use origin::Origin;
use pictures::{Showing, edit_of};
use row::NewRow;
use rune::TextEdit;
use selected::Selected;
use tag::Tag;
use vertical::Slide;

pub(crate) use formula::drawing::{over, over_block};
pub(crate) use held::Held;

/// The most blocks that can come for each one that goes, for the first of them to count as the old ones.
const MOST_FOR_ONE: usize = 4;

/// The pieces of the shown document, and where the caret is.
#[derive(Clone, Debug)]
pub(crate) struct Page {
    pub(crate) split: Split,
    /// The id of each piece.
    ids: Vec<BlockId>,
    /// The id made last.
    last_id: BlockId,
    active: Active,
    /// What the last edit left for the text typed next, until the caret moves.
    kept: Kept,
    /// What edits left for when the caret comes back.
    left: Left,
    /// The row with the caret in [`Where::New`].
    row: Option<NewRow>,
    /// What is selected, if it is not all in the field with the caret.
    selected: Option<Selected>,
    /// The table or drawn block that it started in, which it has whole. Its start alone does not say so: the empty row
    /// right below a block has the same place as its end.
    started_in: Option<BlockId>,
    /// Where the caret was before a composition deleted what was selected. The history does not have the
    /// deletion yet.
    before_composing: Option<Stop>,
    mouse: Mouse,
    /// Where across the page Up and Down go, in points, while one follows the other.
    column: Option<f32>,
    /// How far its table moved the caret since then.
    slide: Slide,
    /// The states of the commands, for the toolbar.
    known: Known,
    /// Counts the changes of what the rows are, so that Rune asks for their keys again.
    revision: u64,
    /// Counts the edits. After one, the id of a block can be the one of another block.
    pub(crate) edits: u64,
    last_edit: Option<pressed::Place>,
    /// Whether the caret was put somewhere since the last edit, even if it came back.
    has_moved: bool,
    /// Backspace or Delete deleted a drawn block and is still held down. Its repeats do nothing.
    is_press_spent: bool,
    part: PartState,
    /// Counts how often the caret came to another block. The last drawing of a diagram is kept for one of these visits.
    visit: u64,
    float: Float,
    open: Option<Open>,
    /// The line with the caret, for Enter on the line of a fence. `None` until it is looked at.
    line: Option<Line>,
    /// What the keys of the open tag bring back. `None` away from the line of a fence.
    tag: Option<Tag>,
}

/// The field with the caret.
#[derive(Clone, Debug)]
struct Active {
    id: BlockId,
    place: Where,
    /// The caret in the document. The field cannot say on which side of hidden text it is.
    caret: u32,
    /// The caret of the field when `caret` was set. Rune moves the one of the field by itself.
    placed: usize,
    /// Where the selection of the field starts, as `placed` is where it ends.
    from: usize,
    /// Whether the caret is at the start of the selection.
    is_backward: bool,
    origin: Origin,
    field: Field,
    /// How the formulas of the field are shown.
    showing: Vec<Showing>,
    edit: TextEdit,
}

/// What the caret is in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Where {
    /// The text of a piece.
    Piece(usize),
    /// What follows the opening fence of code.
    Language(usize),
    /// The text of a cell.
    Cell(CellPlace),
    /// A block that is drawn in place of its code, with a frame. There is no text caret, and text starts a paragraph below.
    On(usize),
    /// A part of a diagram, which has a frame. What is typed becomes its text.
    Part(PartPlace),
    /// A piece, at a place its field does not show, such as after a `---` just typed. The caret is in a
    /// row below it, and text goes on where it is.
    After(usize),
    /// A piece without a field. The caret is in a row below it, and text starts a paragraph there.
    Below(usize),
    /// The row of [`Page::row`], which is this row of the page. Nothing is written for it yet.
    New(usize),
    /// A row in blank lines.
    Row,
    /// The row after the last block, where nothing is written yet.
    End,
}

/// What a row of the page is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Slot {
    Piece(usize),
    /// The empty row with the caret.
    Row,
}

impl Page {
    /// The page of `text`, with the caret at `caret`.
    pub(crate) fn new(text: &str, caret: u32) -> Self {
        let split = split(text);
        let mut last_id = BlockId::default();
        let ids = split.pieces.iter().map(|_| fresh(&mut last_id)).collect();
        let mut page = Self {
            split,
            ids,
            last_id,
            active: Active {
                id: fresh(&mut last_id),
                place: Where::Row,
                caret: 0,
                placed: 0,
                from: 0,
                is_backward: false,
                origin: Origin::Own,
                field: empty_field(),
                showing: Vec::new(),
                edit: TextEdit::new(""),
            },
            kept: Kept::default(),
            left: Left::default(),
            row: None,
            selected: None,
            started_in: None,
            before_composing: None,
            mouse: Mouse::default(),
            column: None,
            slide: Slide::default(),
            known: Known::default(),
            revision: 0,
            edits: 0,
            last_edit: None,
            has_moved: false,
            is_press_spent: false,
            part: PartState::default(),
            visit: 0,
            float: Float::default(),
            open: None,
            line: None,
            tag: None,
        };
        page.last_id = last_id;
        page.set_caret(text, page.past_fence(text, caret));
        page
    }

    /// Takes over an edit of the document, whose text is now `text`, and puts the caret at `caret`. The
    /// field with the caret stays the one with the caret.
    pub(crate) fn update(&mut self, text: &str, made: &Replacement, caret: u32) {
        self.update_by(text, made, caret, None, Kept::default());
    }

    /// Takes over an edit as [`Page::update`] does, which leaves `kept` for the text typed next. `typed` is where the text
    /// is that was typed, if it is one line.
    fn update_by(
        &mut self,
        text: &str,
        made: &Replacement,
        caret: u32,
        typed: Option<ByteRange>,
        mut kept: Kept,
    ) {
        self.drop_formula();
        self.part.text = PartText::Closed;
        let backslashes = std::mem::take(&mut kept.backslashes);
        let line = self.moved_line(made, typed);
        self.tag = self.tag.take().and_then(|tag| tag.after(made));
        self.selected = None;
        self.column = None;
        self.mouse.follow(made);
        self.left.update(made);
        self.left.add(&kept);
        self.kept = kept;
        self.row = None;
        let code = self.code_after(made);
        let change = self.split.update(text, made);
        let mut gone = self.ids[change.removed.clone()].to_vec();
        // A block keeps its measured height with its id. A few tall ones in the place of many short ones would
        // make Rune draw them all to fill the page.
        if change.added > gone.len() * MOST_FOR_ONE {
            gone.clear();
        }
        gone.reverse();
        let last_id = &mut self.last_id;
        let new: Vec<_> = (0..change.added)
            .map(|_| gone.pop().unwrap_or_else(|| fresh(last_id)))
            .collect();
        self.ids.splice(change.removed, new);
        let (place, caret) = match self.place_of(text, caret) {
            // The text goes above the block, into the item that both are in.
            Where::On(piece) | Where::After(piece) if self.kept.above.is_some() => {
                (Where::After(piece), caret)
            }
            // The line above a table went, and comes back with the text that is typed next.
            Where::After(piece) | Where::Cell(CellPlace { piece, .. })
                if self.kept.after.contains(['\r', '\n']) =>
            {
                (Where::After(piece), caret)
            }
            // The dashes of a new table can still be written.
            Where::After(piece)
                if self.is_table(piece) && !self.writes_dashes(text, piece, made, caret) =>
            {
                self.past_cells(text, piece, caret)
            }
            place => (place, caret),
        };
        let id = self.active.id;
        let holder = self.ids.iter().position(|other| *other == id);
        let piece = place.field_piece();
        if holder != piece {
            if let Some(holder) = holder {
                self.ids[holder] = fresh(&mut self.last_id);
            }
            if let Some(piece) = piece {
                self.ids[piece] = id;
            }
        }
        let pieces = &self.split.pieces;
        let is_same =
            |piece: usize| Some((pieces[piece].content.start, pieces.len() - piece)) == code;
        if !piece.is_some_and(is_same) {
            self.visit += 1;
        }
        self.revision += 1;
        self.edits += 1;
        self.last_edit = Some(pressed::Place::of(made));
        self.activate(text, id, place, caret);
        self.left.backslashes = backslashes;
        self.see_line(text, line);
        self.see_tag(text);
    }

    /// Puts the caret at `caret`, or beside it where it cannot be.
    pub(crate) fn set_caret(&mut self, text: &str, caret: u32) {
        let at = near(text, caret) as usize;
        let (place, caret) = match self.place_of(text, at as u32) {
            Where::After(piece) if self.is_fielded(text, piece) => {
                (Where::Piece(piece), self.split.pieces[piece].content.end)
            }
            Where::After(piece) => self.past_cells(text, piece, at as u32),
            Where::Cell(cell) if !self.can_enter(text, cell) => {
                self.past_cells(text, cell.piece, at as u32)
            }
            Where::Row => (Where::Row, (at + quote_signs(&text[at..])) as u32),
            place => (place, at as u32),
        };
        self.go_to(text, place, caret);
    }

    /// The next cell of a table, or the row below a block. Between the cells, text would go where it is not seen.
    fn past_cells(&self, text: &str, piece: usize, caret: u32) -> (Where, u32) {
        let below = || {
            let end = self.spot(text, piece).map(Spot::block_end);
            (Where::Below(piece), end.map_or(caret, |end| end as u32))
        };
        let cell = self.cell_after(text, piece, caret);
        cell.map_or_else(below, |(cell, start)| (Where::Cell(cell), start))
    }

    /// The nearest place to `caret` in this piece. A fence with no line after it ends where the next piece
    /// starts, so there the caret can only be on its line.
    fn caret_in(&self, text: &str, piece: usize, caret: u32) -> u32 {
        let is_inside = self.place_of(text, caret).field_piece() == Some(piece);
        let language = self.split.pieces[piece].language(text);
        match language {
            Some(language) if !is_inside => language.end,
            _ => caret,
        }
    }

    /// Puts the caret in the row after the last block, or at the end of the text if it can go on there.
    pub(crate) fn set_caret_at_end(&mut self, text: &str) {
        if self.has_row_after(text) {
            self.go_to(text, Where::End, text.len() as u32);
            return;
        }
        let last = self.split.pieces.last();
        let end = last.map_or(self.active.caret, |piece| piece.content.end);
        self.set_caret(text, end);
    }

    /// Whether text can start below the last block: it cannot go on in that one.
    fn has_row_after(&self, text: &str) -> bool {
        let Some(last) = self.split.pieces.len().checked_sub(1) else {
            return false;
        };
        let piece = &self.split.pieces[last];
        match piece.kind {
            PieceKind::Code(Some(fence)) => fence.closed,
            // The end of a quote or item ends the HTML in it.
            PieceKind::Html => !piece.levels.is_empty() || !self.split.is_open_html(text, last),
            PieceKind::Table | PieceKind::Rule => true,
            _ => !self.has_field(text, last),
        }
    }

    /// The caret's place in the document.
    pub(crate) fn caret(&self) -> u32 {
        let Active {
            caret,
            placed,
            edit,
            ..
        } = &self.active;
        let shown = edit.range().1;
        if shown == *placed {
            return *caret;
        }
        self.place_in_field(shown).unwrap_or(*caret)
    }

    /// The place in the document of byte `at` of the field with the caret. The caret can be drawn before the
    /// hidden rest of what stands for one character.
    fn place_in_field(&self, at: usize) -> Option<u32> {
        let Active { origin, field, .. } = &self.active;
        let place = at as u32;
        let inside = |unit: &&Unit| unit.range.start < place && place < unit.range.end;
        let unit = field.units.iter().find(inside);
        origin.place(unit.map_or(at, |unit| unit.range.end as usize))
    }

    /// The key of the field that has the keyboard, or would have it.
    pub(crate) fn active_key(&self) -> String {
        match &self.open {
            Some(open) => open.key(),
            None => self.active_target().key(),
        }
    }

    /// The field with the caret.
    pub(crate) fn active_target(&self) -> Target {
        let id = self.active.id;
        match self.active.place {
            Where::Cell(cell) => cell.target(id),
            Where::Part(_) => Target {
                id,
                part: Part::Diagram,
            },
            _ => Target {
                id,
                part: Part::Text,
            },
        }
    }

    /// Gives the keyboard to the field with the caret, or to that of the open formula.
    pub(crate) fn take_focus(&mut self) {
        self.own_edit().focused = true;
    }

    /// The field that shows the text of a piece.
    fn target(&self, piece: usize) -> Target {
        Target {
            id: self.ids[piece],
            part: if self.active.place == Where::Language(piece) {
                Part::BelowFence
            } else {
                Part::Text
            },
        }
    }

    /// The place in the document of byte `offset` of a field, or beside the formula that it is inside of.
    fn caret_at(&self, text: &str, target: Target, offset: usize) -> Option<u32> {
        let piece = self.ids.iter().position(|other| *other == target.id)?;
        let offset = self.out_of_formula(text, target, offset);
        if self.has_active_field(piece, target) {
            return self.active.origin.place(offset);
        }
        Some(if let Part::Cell { row, column } = target.part {
            let cell = self.grid(text, piece)?.cell(row, column)?;
            cell.content.start + offset as u32
        } else {
            let start = self.split.pieces[piece].content.start;
            self.caret_in(text, piece, start + offset as u32)
        })
    }

    /// Whether `target`, which is in `piece`, is the field with the caret.
    fn has_active_field(&self, piece: usize, target: Target) -> bool {
        self.active.place.field_piece() == Some(piece) && target == self.active_target()
    }

    /// The field with the caret, which Rune edits.
    pub(crate) fn edit_mut(&mut self, id: BlockId) -> Option<&mut TextEdit> {
        (self.active.id == id).then_some(&mut self.active.edit)
    }

    /// A move of the caret, which changes no id.
    fn go_to(&mut self, text: &str, place: Where, caret: u32) {
        self.drop_formula();
        let is_left = match (self.active.place, place) {
            (Where::Part(own), Where::On(piece)) => own.piece == piece,
            (Where::On(own), Where::On(piece)) => self.part.is_left && own == piece,
            _ => false,
        };
        self.part = PartState {
            is_left,
            ..PartState::default()
        };
        self.has_moved = true;
        self.selected = None;
        self.started_in = None;
        self.column = None;
        self.row = None;
        let piece = place.field_piece();
        if piece != self.active.place.field_piece() {
            self.visit += 1;
        }
        self.kept = Kept {
            blank: piece.and_then(|piece| self.left.blank_above(text, &self.split, piece)),
            ..Kept::default()
        };
        let id = match place.field_piece() {
            Some(piece) => self.ids[piece],
            None if self.active.place.field_piece().is_none() => self.active.id,
            None => fresh(&mut self.last_id),
        };
        self.activate(text, id, place, caret);
        self.see_line(text, self.same_line());
        self.see_tag(text);
    }

    fn activate(&mut self, text: &str, id: BlockId, place: Where, caret: u32) {
        let row = self.row_index(text);
        let focused = self.active.edit.focused;
        let (origin, field) = self.field_at(text, place, caret);
        let mut edit = edit_of(&field, &[]);
        let caret = match origin.whole(&field) {
            Some(shown) => {
                let caret = caret.clamp(shown.start, shown.end);
                edit.set_caret((caret - shown.start) as usize);
                caret
            }
            None => caret,
        };
        if let Where::Part(_) = place {
            edit.set_caret(field.text.len());
        }
        edit.focused = focused;
        let before = (row, self.active.id);
        if (self.active.id, self.active.place) != (id, place) {
            self.left.backslashes = Backslashes::default();
        }
        self.active = Active {
            id,
            place,
            caret,
            placed: edit.range().1,
            from: edit.range().0,
            is_backward: false,
            origin,
            field,
            // The caller puts in the drawings, since the page does not have them.
            showing: Vec::new(),
            edit,
        };
        let after = (self.row_index(text), id);
        if before != after && (before.0.is_some() || after.0.is_some()) {
            self.revision += 1;
        }
    }

    /// The text that the field in `place` shows, and where it comes from. In a cell, spaces before `caret` show too.
    fn field_at(&self, text: &str, place: Where, caret: u32) -> (Origin, Field) {
        let piece = match place {
            Where::Piece(piece) | Where::Language(piece) => &self.split.pieces[piece],
            Where::Cell(cell) => {
                let cell = self.cell_with(text, cell, caret);
                return cell.map_or_else(
                    || (Origin::Own, empty_field()),
                    |cell| {
                        let origin = Origin::Document(cell.content.start);
                        (origin, self.field_of_cell(text, cell))
                    },
                );
            }
            Where::On(piece) => {
                let start = self.split.pieces[piece].content.start;
                return (Origin::Document(start), empty_field());
            }
            Where::Part(own) => {
                let mut field = empty_field();
                field.text = self.text_of_part(text, own).unwrap_or_default();
                return (Origin::Own, field);
            }
            _ => return (Origin::Own, empty_field()),
        };
        if let (Where::Language(_), Some(range)) = (place, piece.language(text)) {
            let mut field = empty_field();
            text[range.start as usize..range.end as usize].clone_into(&mut field.text);
            return (Origin::Document(range.start), field);
        }
        let field = field(text, piece, &self.split.definitions);
        (Origin::Document(piece.content.start), field)
    }

    /// What the place `caret` is in.
    fn place_of(&self, text: &str, caret: u32) -> Where {
        let Some(at) = Spot::find(text, LineEnding::Lf, &self.split, caret) else {
            return Where::Row;
        };
        let index = at.piece;
        let at_caret = ByteRange::new(caret, caret);
        if self.is_drawn(text, index) && !self.is_in_language(text, index, at_caret) {
            return Where::On(index);
        }
        let piece = &self.split.pieces[index];
        if let Some(language) = piece.language(text) {
            let content = piece.content.start;
            if caret <= language.end && (caret < content || language.end == content) {
                return Where::Language(index);
            }
        }
        if piece.kind == PieceKind::Table {
            let cell = self.cell_around(text, index, caret);
            cell.map_or(Where::After(index), Where::Cell)
        } else if caret > piece.content.end || !self.has_field(text, index) {
            Where::After(index)
        } else {
            Where::Piece(index)
        }
    }

    /// Whether the caret goes to the end of a piece from the syntax after its text.
    fn is_fielded(&self, text: &str, piece: usize) -> bool {
        let is_code = matches!(self.split.pieces[piece].kind, PieceKind::Code(_));
        !is_code && !self.is_table(piece) && self.has_field(text, piece)
    }

    /// Whether a piece has text of its own that the caret can be in. Images with only blanks between them have none, and
    /// what is drawn in place of its code has none.
    pub(crate) fn has_field(&self, text: &str, piece: usize) -> bool {
        if self.is_table(piece) {
            return self.end_cell(text, piece, true).is_some();
        }
        let piece = &self.split.pieces[piece];
        match piece.kind {
            PieceKind::Rule => false,
            PieceKind::Code(_) => !piece.is_drawn(text),
            PieceKind::Paragraph | PieceKind::Heading(_) if !piece.content.is_empty() => {
                has_letters(&field(text, piece, &self.split.definitions))
            }
            _ => true,
        }
    }

    fn spot<'a>(&'a self, text: &'a str, piece: usize) -> Option<Spot<'a>> {
        (piece < self.split.pieces.len()).then_some(Spot {
            text,
            ending: LineEnding::Lf,
            split: &self.split,
            piece,
        })
    }

    /// How many rows the page has.
    fn row_count(&self, text: &str) -> usize {
        self.split.pieces.len() + usize::from(self.row_index(text).is_some())
    }

    /// Which row is the empty one with the caret, if there is one.
    fn row_index(&self, text: &str) -> Option<usize> {
        match self.active.place {
            Where::Piece(_)
            | Where::Language(_)
            | Where::Cell(_)
            | Where::On(_)
            | Where::Part(_) => None,
            // The text of an item just emptied goes above the block that is left in it.
            Where::After(piece) => {
                let block = self.split.pieces.get(piece);
                let is_above = block.is_some_and(|block| self.active.caret <= block.content.start);
                Some(piece + usize::from(!is_above))
            }
            Where::Below(piece) => Some(piece + 1),
            Where::New(row) => Some(row),
            Where::End => Some(self.split.pieces.len()),
            Where::Row => {
                let caret = self.active.caret;
                let after = |piece: &Piece| piece.range.start <= caret;
                let count = self.split.pieces.partition_point(after);
                // Blank lines at the start of the text or of a quote are in the piece below them.
                let last = count.checked_sub(1).and_then(|last| self.spot(text, last));
                let is_above = last.is_some_and(|at| (caret as usize) < at.block_start());
                Some(count - usize::from(is_above))
            }
        }
    }

    /// How deep in quotes the empty row with the caret is.
    fn row_depth(&self, text: &str) -> usize {
        match self.active.place {
            Where::After(piece) | Where::Below(piece) => {
                return self.split.pieces[piece].levels.len();
            }
            Where::Row => {}
            Where::New(_) => return self.row.as_ref().map_or(0, |row| row.depth),
            _ => return 0,
        }
        let before = &text[..self.active.caret as usize];
        let line = before.rfind(['\r', '\n']).map_or(0, |found| found + 1);
        before[line..].matches('>').count()
    }

    fn slot(&self, text: &str, row: usize) -> Slot {
        match self.row_index(text) {
            Some(own) if row == own => Slot::Row,
            Some(own) if row > own => Slot::Piece(row - 1),
            _ => Slot::Piece(row),
        }
    }

    /// The id that keys a row.
    fn id_of(&self, slot: Slot) -> BlockId {
        match slot {
            Slot::Piece(piece) => self.ids[piece],
            Slot::Row => self.active.id,
        }
    }

    /// Whether the next piece goes on with the block of this one.
    fn goes_on(&self, piece: usize) -> bool {
        matches!(self.split.pieces[piece].place, Place::First | Place::Middle)
    }
}

impl Active {
    /// Selects in the field, from `anchor` to `caret`.
    fn select(&mut self, anchor: usize, caret: usize) {
        self.edit.set_selection(anchor, caret);
        (self.from, self.placed) = self.edit.range();
        self.is_backward = anchor > caret;
    }
}

impl Where {
    /// The piece whose field has the caret.
    fn field_piece(self) -> Option<usize> {
        match self {
            Self::Piece(piece) | Self::Language(piece) | Self::On(piece) => Some(piece),
            Self::Cell(cell) => Some(cell.piece),
            Self::Part(place) => Some(place.piece),
            Self::After(_) | Self::Below(_) | Self::New(_) | Self::Row | Self::End => None,
        }
    }

    /// The piece that the caret is in or below.
    fn piece(self) -> Option<usize> {
        match self {
            Self::Piece(piece)
            | Self::Language(piece)
            | Self::On(piece)
            | Self::After(piece)
            | Self::Below(piece) => Some(piece),
            Self::Cell(cell) => Some(cell.piece),
            Self::Part(place) => Some(place.piece),
            Self::New(_) | Self::Row | Self::End => None,
        }
    }
}

/// The nearest place in `text` that the caret can be at.
fn near(text: &str, caret: u32) -> u32 {
    let at = text.floor_char_boundary(caret as usize);
    (at + usize::from(is_inside_crlf(text, at))) as u32
}

/// A new id.
fn fresh(last: &mut BlockId) -> BlockId {
    *last = last.next();
    *last
}

/// How long the signs of quotes at the start of `below` are, if nothing else is on that line. Text before them would
/// be out of the quote.
fn quote_signs(below: &str) -> usize {
    let line = below.split(['\r', '\n']).next().unwrap_or_default();
    let signs = line.trim_end();
    if !signs.ends_with('>') || !signs.trim_matches(['>', ' ', '\t']).is_empty() {
        return 0;
    }
    signs.len() + usize::from(line[signs.len()..].starts_with(' '))
}

/// Whether a field shows anything but images and blanks.
fn has_letters(field: &Field) -> bool {
    let is_formula = |unit: &Unit| matches!(unit.kind, UnitKind::Math { .. });
    let mut shown = 0;
    let ends = field.hidden.iter().map(|range| (range.start, range.end));
    let end = field.text.len() as u32;
    let mut parts = ends.chain([(end, end)]);
    field.units.iter().any(is_formula)
        || parts.any(|(start, end)| {
            let text = &field.text[shown as usize..start as usize];
            shown = end;
            !text.bytes().all(|byte| byte.is_ascii_whitespace())
        })
}

fn empty_field() -> Field {
    Field {
        text: String::new(),
        hidden: Vec::new(),
        units: Vec::new(),
        spans: Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
pub(crate) mod whole_tests;

#[cfg(test)]
mod selection_tests;

#[cfg(test)]
mod undo_tests;

#[cfg(test)]
mod extend_tests;
