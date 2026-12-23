//! The keys that go from one block to another, or change what a block is. The field with the caret does
//! the others.

use nagira_core::history::StepKind;
use nagira_core::newline::LineEnding;
use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_markdown::PieceKind;
use nagira_markdown::edit::{
    Above, Edited, Kept, Spot, backspace_at_start, backspace_on_row, delete, delete_at_end,
    delete_on_row, enter, enter_on_row, hard_break, indent, indent_item, leave_item, unindent,
    unindent_item,
};
use nagira_render::{Field, UnitKind};
use rune::text::Affinity;
use rune::{Key, KeyEvent, KeyPlatform, Mods, TextLine, Tx};

use super::draw::{Target, field_key};
use super::{Page, Where};
use crate::State;
use crate::document::Document;

/// How often a block that is not built yet is looked for again. It is built in a frame after the page
/// scrolled to it.
const TRIES: u32 = 4;

/// A key that has a rule in Markdown.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Press {
    Enter,
    HardBreak,
    Backspace,
    Delete,
    Indent,
    Unindent,
}

impl Press {
    /// The step of the history that the key makes.
    const fn step(self) -> StepKind {
        match self {
            Self::Enter | Self::HardBreak => StepKind::LineBreak,
            Self::Backspace | Self::Delete => StepKind::Deletion,
            Self::Indent | Self::Unindent => StepKind::Indent,
        }
    }
}

/// Handles a key before the field with the caret does. Returns whether it was taken.
pub(super) fn page_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let active = |s: &State| s.page.as_ref().map(|page| page.active.id);
    let before = active(s);
    let is_taken = take_key(s, ev, tx);
    if let Some(id) = active(s).filter(|_| active(s) != before) {
        reveal(tx, id);
    }
    is_taken
}

/// Scrolls to the block that got the caret if it is out of view and so not built. Rune scrolls to the
/// caret of one that is.
fn reveal(tx: &mut Tx, id: BlockId) {
    tx.text_line(field_key(id), 0, move |s: &mut State, line, tx| {
        if line.is_none() {
            tx.scroll_into_view(s.page_row_key(id));
        }
    });
}

impl State {
    /// The key of the row with the caret.
    pub(crate) fn caret_row_key(&self) -> String {
        let id = self.page.as_ref().map(|page| page.active.id);
        self.page_row_key(id.unwrap_or_default())
    }

    /// Scrolls to the block with the caret.
    pub(crate) fn reveal_page_caret(&self, tx: &mut Tx) {
        if let Some(page) = &self.page {
            reveal(tx, page.active.id);
        }
    }
}

/// An input method keeps the keys while it composes.
fn take_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.is_composing() {
        return false;
    }
    let Some(page) = &mut s.page else {
        return false;
    };
    let mods = ev.mods;
    let is_plain = !mods.cmd && !mods.ctrl && !mods.alt;
    let is_vertical = matches!(ev.key, Key::Up | Key::Down);
    if !is_vertical || !is_plain || mods.shift {
        page.column = None;
    }
    // On a Mac, Command with an arrow goes to the end of the line or of the document.
    let is_mac_end = mods.cmd && tx.key_platform() == KeyPlatform::Mac;
    let is_far = match ev.key {
        Key::Home | Key::End => mods.cmd || mods.ctrl,
        _ => is_vertical && is_mac_end,
    };
    let has_selection = page.selection().start < page.selection().end;
    let press = match ev.key {
        // Tab never leaves the page.
        Key::Tab | Key::Enter if !is_plain => return true,
        Key::Tab if mods.shift => Press::Unindent,
        Key::Tab => Press::Indent,
        Key::Enter if mods.shift => Press::HardBreak,
        Key::Enter => Press::Enter,
        _ if has_selection => return false,
        Key::Backspace if page.is_at_edge(false) => Press::Backspace,
        Key::Delete if page.is_at_edge(true) => Press::Delete,
        _ if mods.shift => return false,
        _ if is_far => {
            let to_end = matches!(ev.key, Key::End | Key::Down);
            return s
                .on_page(|page, doc| page.go_far(doc.text(), to_end))
                .is_some();
        }
        Key::Left | Key::Right if !is_mac_end => {
            return s
                .on_page(|page, doc| page.go_sideways(doc.text(), ev.key == Key::Right))
                .unwrap_or(false);
        }
        _ if is_vertical => return go_vertically(s, tx, ev.key == Key::Down),
        _ => return false,
    };
    s.on_page(|page, doc| {
        page.recorded(doc, press.step(), |page, doc| page.press(doc, press));
        if page.has_open_row() {
            doc.end_run();
        }
    })
    .is_some()
}

/// Goes to the line above or below, at the place across the page where the first of these keys was
/// pressed.
fn go_vertically(s: &mut State, tx: &mut Tx, down: bool) -> bool {
    let (Some(page), Some(doc)) = (&mut s.page, &s.doc) else {
        return false;
    };
    let key = field_key(page.active.id);
    let is_edge = tx.input_at_visual_edge(&key, !down);
    let (Some([x, y, _, height]), Some(is_edge)) = (tx.input_caret(&key), is_edge) else {
        let arrow = KeyEvent {
            key: if down { Key::Down } else { Key::Up },
            mods: Mods::default(),
        };
        find_caret(tx, page.active.id, arrow, TRIES);
        return true;
    };
    let column = *page.column.get_or_insert(x);
    if is_edge {
        match page.beside(doc.text(), down) {
            Some(piece) => {
                // Such code has no field of its own while the caret is on the line of its fence.
                let is_hidden = page.active.place == Where::Language(piece)
                    && page.split.pieces[piece].content.is_empty();
                if is_hidden {
                    page.go_into(doc.text(), piece, true);
                } else {
                    find_line(tx, page.target(piece), column, down, TRIES);
                }
            }
            None if down => page.go_after_last(doc.text(), Some(column)),
            None => {}
        }
        return true;
    }
    // The field keeps the column itself, unless the caret came from another block to a shorter line.
    if (column - x).abs() < 1.0 {
        return false;
    }
    let id = page.active.id;
    let y = y + if down { height * 1.5 } else { height * -0.5 };
    tx.text_at_in(key, column, y, true, move |s: &mut State, hit, _| {
        if let Some(hit) = hit {
            let [left, _, width, _] = hit.rect();
            go_to_column(
                s,
                Target::active(id),
                hit.offset(),
                column,
                column > left + width / 2.0,
            );
        }
    });
    true
}

/// Scrolls to the block with the caret, which is out of view, and presses the key again there.
fn find_caret(tx: &mut Tx, id: BlockId, arrow: KeyEvent, tries: u32) {
    let found = move |s: &mut State, line: Option<TextLine>, tx: &mut Tx| {
        if line.is_some() {
            tx.send_key(arrow);
        } else if tries > 0 {
            tx.scroll_into_view(s.page_row_key(id));
            find_caret(tx, id, arrow, tries - 1);
        }
    };
    tx.text_line(field_key(id), 0, found);
}

/// Puts the caret on the first or last line of a block. One out of view is not built, so the page
/// scrolls to it first.
fn find_line(tx: &mut Tx, target: Target, column: f32, down: bool, tries: u32) {
    let found = move |s: &mut State, offset: Option<usize>, tx: &mut Tx| match offset {
        Some(offset) => go_to_column(s, target, offset, column, down),
        None if tries > 0 => {
            tx.scroll_into_view(s.page_row_key(target.id));
            find_line(tx, target, column, down, tries - 1);
        }
        None => {}
    };
    tx.text_offset_on_edge_line(target.key(), down, column, found);
}

/// Puts the caret at byte `offset` of a field. Where a line wraps, it is at the end of the line above
/// the break or at the start of the one below.
fn go_to_column(s: &mut State, target: Target, offset: usize, column: f32, is_line_end: bool) {
    s.on_page(|page, doc| {
        let Some(caret) = page.caret_at(doc.text(), target, offset) else {
            return;
        };
        page.set_caret(doc.text(), caret);
        page.column = Some(column);
        page.active.edit.affinity = if is_line_end {
            Affinity::Upstream
        } else {
            Affinity::Downstream
        };
        page.take_focus();
    });
}

/// A key in an item without text, with a block of the same item right below. The caret is on the line of
/// the marker, but Markdown has the item start with that block, which is the piece of `at`.
fn on_empty_item(at: Spot<'_>, above: &Above, press: Press) -> Option<Edited> {
    let stays = |mut edited: Edited| {
        edited.kept.above = Some(Above {
            at: edited.caret,
            end: above.end.clone(),
        });
        edited
    };
    match press {
        Press::Enter => unindent_item(at, above.at)
            .map(stays)
            .or_else(|| leave_item(at, above.at)),
        Press::Backspace => leave_item(at, above.at),
        Press::Indent => indent_item(at, above.at).map(stays),
        Press::Unindent => unindent_item(at, above.at).map(stays),
        Press::Delete | Press::HardBreak => None,
    }
}

impl Page {
    /// Makes the edit of a key, if there is one here.
    fn press(&mut self, doc: &mut Document, press: Press) {
        let selected = self.selection();
        if press == Press::HardBreak && !self.can_break(doc, selected) {
            return;
        }
        if matches!(press, Press::Enter | Press::HardBreak) && !selected.is_empty() {
            self.write(doc, selected, "");
            // Enter in an empty item or quote goes out of it, which takes a key of its own.
            if self.is_emptied() {
                return;
            }
        }
        if self.press_on_new_row(doc, press) {
            return;
        }
        match self.pressed(doc.text(), doc.ending(), press) {
            Some(edited) if edited.kept.is_row => {
                self.open_row(doc.text(), edited.made, edited.caret);
            }
            Some(edited) => self.make(doc, Some(edited)),
            None => {}
        }
    }

    /// Whether a line can break in place of `selected`. Otherwise its text stays.
    fn can_break(&self, doc: &Document, selected: ByteRange) -> bool {
        if selected.is_empty() {
            return true;
        }
        let breaks = || {
            let (text, ending) = (doc.text(), doc.ending());
            let Edited { made, caret, .. } = self.edited(text, ending, selected, "")?;
            let (made, caret) = made.apart_at(text, caret);
            let text = made.apply(text)?;
            let mut after = self.clone();
            after.update(&text, &made, caret);
            after.pressed(&text, ending, Press::HardBreak)
        };
        breaks().is_some()
    }

    /// Whether the deletion just made left no text in the block with the caret.
    fn is_emptied(&self) -> bool {
        match self.active.place {
            Where::Row => true,
            Where::Piece(piece) if self.split.pieces[piece].kind == PieceKind::Empty => true,
            _ => self.kept.above.is_some(),
        }
    }

    /// The edit of a key where the caret is.
    pub(super) fn pressed(&self, text: &str, ending: LineEnding, press: Press) -> Option<Edited> {
        let caret = self.caret();
        let piece = match self.active.place {
            Where::Row => {
                return match press {
                    Press::Enter => enter_on_row(text, ending, caret),
                    Press::Backspace => backspace_on_row(text, ending, &self.split, caret),
                    Press::Delete => delete_on_row(text, ending, &self.split, caret),
                    _ => None,
                };
            }
            Where::New(_) => return None,
            Where::End => self.split.pieces.len().checked_sub(1)?,
            Where::Piece(piece)
            | Where::Language(piece)
            | Where::After(piece)
            | Where::Below(piece) => piece,
        };
        let at = Spot {
            text,
            ending,
            split: &self.split,
            piece,
        };
        let above = self.kept.above.as_ref();
        let edited = match above {
            Some(above) => on_empty_item(at, above, press),
            None => self.pressed_in(at, press),
        }?;
        // An item that comes out is below another one, where it can be empty.
        let caret = above.map_or(caret, |above| above.at);
        let is_out = matches!(press, Press::Enter | Press::Unindent)
            && self.kept.blank.is_some()
            && unindent_item(at, caret).is_some();
        Some(if is_out {
            edited.without_blank(text, &self.kept)
        } else {
            edited
        })
    }

    /// The edit of a key in the piece of `at`, or below it.
    fn pressed_in(&self, at: Spot<'_>, press: Press) -> Option<Edited> {
        let (text, caret) = (at.text, self.caret());
        match (self.active.place, press) {
            (Where::End, Press::Enter) | (Where::End | Where::Language(_), Press::Delete) => None,
            (_, Press::Enter) => enter(at, caret),
            (Where::End | Where::Below(_), Press::Backspace) => self.backspace_below(at),
            (Where::After(_) | Where::Language(_), Press::Backspace) => {
                let last = text[..caret as usize].chars().next_back()?;
                let range = ByteRange::new(caret - last.len_utf8() as u32, caret);
                Some(delete(at, range, &Kept::default()))
            }
            (_, Press::Backspace) => backspace_at_start(at, self.left.gap.as_ref()),
            (_, Press::Delete) => delete_at_end(at, self.left.gap.as_ref()),
            (Where::Piece(_), Press::HardBreak) => hard_break(at, caret),
            (Where::Piece(_), Press::Indent) => indent(at, caret),
            (Where::Piece(_), Press::Unindent) => unindent(at, caret),
            _ => None,
        }
    }

    /// Backspace in the row below a block: a rule or an image goes, and the caret goes back to code.
    fn backspace_below(&self, at: Spot<'_>) -> Option<Edited> {
        let piece = &self.split.pieces[at.piece];
        match piece.kind {
            PieceKind::Table => None,
            PieceKind::Code(_) | PieceKind::Html | PieceKind::Source => Some(Edited {
                made: Replacement {
                    range: ByteRange::new(piece.content.end, piece.content.end),
                    text: String::new(),
                },
                caret: piece.content.end,
                kept: Kept::default(),
            }),
            _ => Some(delete(at, piece.content, &Kept::default())),
        }
    }

    /// Whether nothing shows in the field before the caret, or after it.
    fn is_at_edge(&self, forward: bool) -> bool {
        let field = &self.active.field;
        let caret = self.active.edit.range().1 as u32;
        let range = if forward {
            ByteRange::new(caret, field.text.len() as u32)
        } else {
            ByteRange::new(0, caret)
        };
        self.active.place.field_piece().is_none() || !shows(field, range)
    }

    /// Goes to the next block at the end of one, or to the one before at the start. Returns whether the
    /// caret was there.
    fn go_sideways(&mut self, text: &str, right: bool) -> bool {
        let forward = right != is_right_to_left(&self.active.field.text);
        if !self.is_at_edge(forward) {
            return false;
        }
        match self.beside(text, forward) {
            Some(piece) => self.go_into(text, piece, forward),
            None if forward => self.go_after_last(text, None),
            None => {}
        }
        true
    }

    /// Goes to the start or the end of the document.
    fn go_far(&mut self, text: &str, to_end: bool) {
        if to_end {
            self.set_caret_at_end(text);
            return;
        }
        let first = (0..self.split.pieces.len()).find(|&piece| self.has_field(text, piece));
        match first {
            Some(piece) => self.go_into(text, piece, true),
            None => self.set_caret(text, 0),
        }
    }

    /// Goes to the start of a block, or to its end.
    pub(super) fn go_into(&mut self, text: &str, piece: usize, at_start: bool) {
        let content = self.split.pieces[piece].content;
        let caret = if at_start { content.start } else { content.end };
        self.set_caret(text, self.caret_in(text, piece, caret));
        if at_start && self.active.place == Where::Language(piece) {
            self.set_caret(text, self.active.start);
        }
    }

    /// The nearest block after or before the caret that the caret can be in.
    pub(super) fn beside(&self, text: &str, forward: bool) -> Option<usize> {
        let count = self.split.pieces.len();
        let row = self.row_index(text);
        let (before, after) = match self.active.place {
            Where::Piece(piece) => (piece, piece + 1),
            Where::Language(piece) => {
                let start = self.split.pieces[piece].content.start;
                let has_code = self.place_of(text, start) == Where::Piece(piece);
                (piece, if has_code { piece } else { piece + 1 })
            }
            _ => (row.unwrap_or(count), row.unwrap_or(count)),
        };
        let has_field = |piece: &usize| self.has_field(text, *piece);
        if forward {
            (after..count).find(has_field)
        } else {
            (0..before).rev().find(has_field)
        }
    }

    /// Goes to the row after the last block, if there is one and the caret is before it.
    fn go_after_last(&mut self, text: &str, column: Option<f32>) {
        let is_there = self.row_index(text) == Some(self.split.pieces.len());
        if !is_there && self.has_row_after(text) {
            self.set_caret_at_end(text);
        }
        self.column = column;
    }
}

/// Whether anything in `range` of a field is seen. An image is.
fn shows(field: &Field, range: ByteRange) -> bool {
    let shared = |other: &ByteRange| {
        let start = other.start.max(range.start);
        other.end.min(range.end).saturating_sub(start)
    };
    let is_image = |kind: &UnitKind| matches!(kind, UnitKind::Image { .. });
    let mut images = field.units.iter().filter(|unit| is_image(&unit.kind));
    let hidden: u32 = field.hidden.iter().map(shared).sum();
    hidden < range.end - range.start || images.any(|unit| shared(&unit.range) > 0)
}

/// Whether a text runs from right to left, by its first letter: Hebrew, Arabic and the scripts
/// beside them.
fn is_right_to_left(text: &str) -> bool {
    let first = text.chars().find(|c| c.is_alphabetic());
    first.is_some_and(
        |c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'),
    )
}

#[cfg(test)]
pub(super) mod tests;
