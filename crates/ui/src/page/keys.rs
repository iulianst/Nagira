//! The keys that go from one block to another, or change what a block is. The field with the caret does
//! the others.

use nagira_core::history::StepKind;
use nagira_core::newline::LineEnding;
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{
    Above, Edited, Kept, Spot, backspace_at_start, backspace_on_row, delete, delete_at_end,
    delete_on_row, end_code, enter, enter_on_row, hard_break, indent, indent_item, leave_item,
    unindent, unindent_item,
};
use nagira_markdown::{Piece, PieceKind};
use rune::{Chord, Key, KeyEvent, KeyPlatform, Mods, Tx};

use super::cells::CellPlace;
use super::diagram::PartPlace;
use super::diagram::keys::part_key;
use super::draw::{Part, Target};
use super::formula::keys::formula_key;
use super::input::Input;
use super::pictures::shows;
use super::replaced::edit_selection;
use super::vertical::{extend_by_page, find_caret, go_vertically};
use super::{Page, Where};
use crate::State;
use crate::document::Document;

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
    if s.page.as_ref().is_some_and(Page::is_formula_open) {
        return formula_key(s, ev, tx);
    }
    if ev.key == Key::Enter && ev.mods == Mods::default() && !tx.key_repeat() && s.open_formula() {
        return true;
    }
    let active = |s: &State| s.page.as_ref().map(Page::active_target);
    let before = active(s);
    s.leave_closed();
    let is_taken = take_key(s, ev, tx);
    // A part of a diagram is in view when it comes or goes, and its field is another one than that of the diagram.
    let block = |target: Option<Target>| {
        target.map(|own| Target {
            part: if own.part == Part::Diagram {
                Part::Text
            } else {
                own.part
            },
            ..own
        })
    };
    if let Some(target) = active(s).filter(|_| block(active(s)) != block(before)) {
        reveal(tx, target);
    }
    is_taken
}

/// Scrolls to the block that got the caret if it is out of view and so not built. Rune scrolls to the
/// caret of one that is.
fn reveal(tx: &mut Tx, target: Target) {
    tx.text_line(target.key(), 0, move |s: &mut State, line, tx| {
        if line.is_none() {
            tx.scroll_into_view(s.page_row_key(target.id));
        }
    });
}

impl State {
    fn select_formula(&mut self, forward: bool) -> bool {
        self.on_page(|page, doc| page.select_formula(doc.text(), forward))
            .unwrap_or(false)
    }

    /// Opens the formula that is selected, or the block with the caret. Returns whether there is one.
    fn open_formula(&mut self) -> bool {
        !self.is_composing()
            && self.on_page(|page, doc| page.open_selected(doc.text())) == Some(true)
    }

    fn is_at_edge(&self, forward: bool) -> bool {
        let page = self.page.as_ref();
        page.is_some_and(|page| page.is_at_edge(forward))
    }

    /// Puts the caret beside a formula that is not open. Only right behind the `$` that made one, it is inside.
    fn leave_closed(&mut self) {
        self.on_page(|page, doc| {
            if page.kept.new_formula.is_none() && !page.is_composing() {
                page.leave_closed(doc.text());
            }
        });
    }

    /// Whether the caret is inside a formula that is not open, as behind a `$` that made one.
    fn is_in_closed(&self) -> bool {
        self.page.as_ref().is_some_and(Page::is_in_closed)
    }

    /// Deletes what is seen before or after the caret, for a key of that. Returns whether it did.
    fn delete_shown(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let platform = tx.key_platform();
        let forward = match (&ev.key, ev.control_binding_on(platform)) {
            (Key::Delete, _) | (_, Some('d')) => true,
            (Key::Backspace, _) | (_, Some('h')) => false,
            _ => return false,
        };
        let made = self.on_page(|page, doc| {
            let range = page.next_shown(doc.text(), ev, forward, platform)?;
            let kind = StepKind::Deletion;
            page.recorded(doc, kind, |page, doc| {
                page.write(doc, range, "", Input::Deleted);
            });
            Some(())
        });
        let is_made = made.flatten().is_some();
        if is_made {
            // As when Rune deletes: a block that becomes another one is there at once.
            tx.instant();
        }
        is_made
    }

    /// The key of the row with the caret.
    pub(crate) fn caret_row_key(&self) -> String {
        let id = self.page.as_ref().map(|page| page.active.id);
        self.page_row_key(id.unwrap_or_default())
    }

    /// Scrolls to the block with the caret.
    pub(crate) fn reveal_page_caret(&self, tx: &mut Tx) {
        if let Some(page) = &self.page {
            reveal(tx, page.active_target());
        }
    }
}

/// The usual key for cutting, if `ev` is Shift+Delete where that cuts: Rune does so in each field, but not on a Mac.
fn as_cut(ev: &KeyEvent, tx: &Tx) -> Option<KeyEvent> {
    let is_cut = tx.key_platform() != KeyPlatform::Mac
        && Chord::parse("shift+delete").is_ok_and(|chord| chord.matches_tx(ev, tx));
    is_cut.then(|| KeyEvent {
        key: Key::Command('x'),
        mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    })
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
    let is_cut = Chord::parse("mod+x").is_ok_and(|chord| chord.matches_tx(ev, tx));
    let deletes = is_cut || matches!(ev.key, Key::Backspace | Key::Delete);
    if page.is_spent(tx.key_repeat(), deletes) {
        return true;
    }
    // A held key does nothing more, or says again why not.
    if !tx.key_repeat() {
        page.part.refused = None;
    }
    let is_plain = !mods.cmd && !mods.ctrl && !mods.alt;
    let is_vertical = matches!(ev.key, Key::Up | Key::Down);
    let is_page = matches!(ev.key, Key::PageUp | Key::PageDown);
    if !(is_vertical && is_plain || is_page) {
        page.column = None;
    }
    // On a Mac, Command with an arrow goes to the end of the line or of the document.
    let is_mac_end = mods.cmd && tx.key_platform() == KeyPlatform::Mac;
    let is_far = match ev.key {
        Key::Home | Key::End => mods.cmd || mods.ctrl,
        _ => is_vertical && is_mac_end,
    };
    let is_all = Chord::parse("mod+a").is_ok_and(|chord| chord.matches_tx(ev, tx));
    if s.on_page(|page, doc| page.tag_key(doc, ev, is_all)) == Some(true) {
        return true;
    }
    if let Some(is_taken) = part_key(s, ev, is_all, is_far, tx) {
        return is_taken;
    }
    let cut = as_cut(ev, tx);
    let ev = cut.as_ref().unwrap_or(ev);
    if is_all {
        return s.on_page(|page, doc| page.select_all(doc.text())).is_some();
    }
    if ev.key == Key::Escape {
        return s
            .on_page(|page, doc| page.unselect(doc.text()))
            .unwrap_or(false);
    }
    let page = s.page.as_ref();
    let has_blocks = page.is_some_and(|page| page.selected.is_some());
    if (has_blocks || page.is_some_and(|page| page.own_drawn().is_some()))
        && edit_selection(s, ev, tx)
    {
        return true;
    }
    let is_motion =
        is_vertical || is_page || matches!(ev.key, Key::Left | Key::Right | Key::Home | Key::End);
    if mods.shift && is_motion {
        return extend(s, ev, tx, is_far, is_mac_end);
    }
    if has_blocks && leave_selection(s, ev, tx, is_mac_end) {
        return true;
    }
    let Some(page) = &s.page else {
        return false;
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
        // The next press deletes it.
        Key::Backspace | Key::Delete if s.select_formula(ev.key == Key::Delete) => return true,
        // The `$` that made a formula is not seen before the caret.
        Key::Backspace if s.is_at_edge(false) && !s.is_in_closed() => Press::Backspace,
        Key::Delete if s.is_at_edge(true) => Press::Delete,
        _ if s.delete_shown(ev, tx) => return true,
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
        _ if is_vertical => return go_vertically(s, tx, ev.clone()),
        _ => return false,
    };
    make_step(s, press, tx)
}

/// Makes the edit of a key as one step. Returns whether there is a page for it.
fn make_step(s: &mut State, press: Press, tx: &mut Tx) -> bool {
    let on_new_fence = |(page, doc): (&Page, &Document)| page.is_on_new_fence(doc.text());
    if s.page
        .as_ref()
        .zip(s.doc.as_ref())
        .is_some_and(on_new_fence)
    {
        // What the fence made code of comes back at once, and does not slide up from below that code.
        tx.instant();
    }
    s.on_page(|page, doc| {
        // In a table, the only edit of these keys is the row that Tab adds.
        let step = if page.active_cell().is_some() {
            StepKind::TableRow
        } else {
            press.step()
        };
        page.recorded(doc, step, |page, doc| page.press(doc, press));
        if page.has_open_row() {
            doc.end_run();
        }
    })
    .is_some()
}

/// Handles a key that takes the end of the selection along. The field does so inside its text.
fn extend(s: &mut State, ev: &KeyEvent, tx: &mut Tx, is_far: bool, is_mac_end: bool) -> bool {
    let is_forward = matches!(ev.key, Key::Right | Key::Down | Key::End);
    match ev.key {
        _ if is_far => s
            .on_page(|page, doc| page.extend_far(doc.text(), is_forward))
            .is_some(),
        Key::Left | Key::Right if !is_mac_end => s
            .on_page(|page, doc| page.extend_sideways(doc.text(), is_forward))
            .unwrap_or(false),
        Key::Up | Key::Down if !ev.mods.alt => go_vertically(s, tx, ev.clone()),
        Key::PageUp | Key::PageDown => {
            extend_by_page(s, tx, ev.clone());
            true
        }
        _ => false,
    }
}

/// Handles a key that ends a selection over several blocks: the caret goes on from one of its ends.
/// Returns whether nothing is left to do.
fn leave_selection(s: &mut State, ev: &KeyEvent, tx: &mut Tx, is_mac_end: bool) -> bool {
    let to_end = matches!(ev.key, Key::Right | Key::Down);
    let is_arrow = matches!(ev.key, Key::Left | Key::Right | Key::Up | Key::Down);
    let is_end = matches!(ev.key, Key::Home | Key::End);
    if !is_arrow && !is_end {
        return false;
    }
    let has_mods = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || is_mac_end;
    s.on_page(|page, doc| {
        if is_end || has_mods {
            page.unselect(doc.text());
        } else {
            page.leave_selection(doc.text(), to_end);
        }
    });
    if is_end || has_mods {
        return false;
    }
    if let (Key::Up | Key::Down, Some(page)) = (&ev.key, &s.page) {
        find_caret(tx, page.active_target(), ev.clone());
    }
    true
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
    pub(super) fn press(&mut self, doc: &mut Document, press: Press) {
        if matches!(press, Press::Indent | Press::Unindent) {
            self.keep_tag(doc, |page, doc| page.make_press(doc, press));
        } else {
            self.make_press(doc, press);
        }
    }

    fn make_press(&mut self, doc: &mut Document, press: Press) {
        if let Some(cell) = self.active_cell() {
            self.press_in_cell(doc, cell, press);
            return;
        }
        if self.own_drawn().is_some() {
            return;
        }
        let is_break = matches!(press, Press::Enter | Press::HardBreak);
        let selected = self.ends();
        let has_selection = !selected.range().is_empty();
        // In code, a key of the indent is for the line with the caret.
        let shifts = self.selected.is_some() || has_selection && !self.is_in_code();
        if !is_break && shifts {
            self.shift_selected(doc, selected, press);
            return;
        }
        if press == Press::HardBreak && has_selection && !self.can_break(doc) {
            return;
        }
        if is_break && has_selection {
            self.delete_selected(doc);
            // Enter in an empty item or quote goes out of it, which takes a key of its own.
            if self.is_emptied() {
                return;
            }
        }
        if press == Press::Backspace
            && !has_selection
            && let Some(table) = self.table_above(doc.text())
        {
            self.go_into(doc.text(), table, false);
            return;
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

    /// The table that the caret is in the line below of, while nothing is written there.
    fn table_above(&self, text: &str) -> Option<usize> {
        let pieces = &self.split.pieces;
        let above = match self.active.place {
            Where::Below(piece) => piece,
            Where::End => pieces.len().checked_sub(1)?,
            // An item without text can be there too, and Backspace leaves that.
            Where::Row if self.kept.above.is_none() => {
                let starts = |piece: &Piece| piece.content.start < self.active.caret;
                pieces.iter().rposition(starts)?
            }
            _ => return None,
        };
        (self.is_table(above) && self.has_field(text, above)).then_some(above)
    }

    /// Whether a line can break in place of what is selected. Otherwise its text stays.
    fn can_break(&self, doc: &Document) -> bool {
        let breaks = || {
            let (text, ending) = (doc.text(), doc.ending());
            let Edited { made, caret, .. } = self.deletion(doc)?;
            let (made, caret) = made.apart_at(text, caret);
            let text = made.apply(text)?;
            let mut after = self.clone();
            after.update(&text, &made, caret);
            after.pressed(&text, ending, Press::HardBreak)
        };
        breaks().is_some()
    }

    pub(super) fn is_in_code(&self) -> bool {
        let piece = self.active.place.field_piece();
        piece.is_some_and(|piece| matches!(self.split.pieces[piece].kind, PieceKind::Code(_)))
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
            Where::Cell(_) | Where::New(_) | Where::On(_) | Where::Part(_) => return None,
            // Nothing is on the line above the table yet, not even an item of its own.
            Where::After(piece)
                if self.is_table(piece)
                    && self.kept.above.is_none()
                    && caret <= self.split.pieces[piece].content.start =>
            {
                return None;
            }
            Where::Row => {
                return match press {
                    Press::Enter => enter_on_row(text, ending, caret),
                    Press::Backspace => backspace_on_row(text, ending, &self.split, caret),
                    Press::Delete => delete_on_row(text, ending, &self.split, caret),
                    _ => None,
                };
            }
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
            (_, Press::Enter | Press::HardBreak) if self.is_on_new_fence(text) => {
                end_code(at).or_else(|| enter(at, caret))
            }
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
    pub(super) fn is_at_edge(&self, forward: bool) -> bool {
        let field = &self.active.field;
        let caret = self.active.edit.focus;
        let range = if forward {
            caret..field.text.len()
        } else {
            0..caret
        };
        self.active.place.field_piece().is_none() || !shows(field, &range)
    }

    /// Goes to the next block at the end of one, or to the one before at the start. Returns whether the
    /// caret was there.
    fn go_sideways(&mut self, text: &str, right: bool) -> bool {
        let forward = right != is_right_to_left(&self.active.field.text);
        if !self.is_at_edge(forward) {
            return false;
        }
        if let Some(cell) = self.next_cell(text, forward) {
            self.go_to_cell(text, cell, forward);
            return true;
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
        let first = (0..self.split.pieces.len()).find(|&piece| self.has_stop(text, piece));
        match first {
            Some(piece) => self.go_into(text, piece, true),
            None => self.set_caret(text, 0),
        }
    }

    /// Goes to the start of a block, or to its end.
    pub(super) fn go_into(&mut self, text: &str, piece: usize, at_start: bool) {
        if let Some(cell) = self.end_cell(text, piece, at_start) {
            self.go_to_cell(text, cell, at_start);
            return;
        }
        let content = self.split.pieces[piece].content;
        let caret = if at_start { content.start } else { content.end };
        self.set_caret(text, self.caret_in(text, piece, caret));
        if at_start
            && self.active.place == Where::Language(piece)
            && let Some(start) = self.active.origin.place(0)
        {
            self.set_caret(text, start);
        }
    }

    /// The nearest block after or before the caret that the caret can be in.
    pub(super) fn beside(&self, text: &str, forward: bool) -> Option<usize> {
        self.beside_with(text, forward, |piece| self.has_stop(text, piece))
    }

    /// The nearest block after or before the caret for which `is_wanted` holds.
    pub(super) fn beside_with(
        &self,
        text: &str,
        forward: bool,
        is_wanted: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let count = self.split.pieces.len();
        let row = self.row_index(text);
        let (before, after) = match self.active.place {
            Where::Piece(piece) | Where::On(piece) | Where::Cell(CellPlace { piece, .. }) => {
                (piece, piece + 1)
            }
            Where::Part(PartPlace { piece, .. }) => (piece, piece + 1),
            Where::Language(piece) => {
                let start = self.split.pieces[piece].content.start;
                let place = self.place_of(text, start);
                let has_code = place == Where::Piece(piece) || place == Where::On(piece);
                (piece, if has_code { piece } else { piece + 1 })
            }
            _ => (row.unwrap_or(count), row.unwrap_or(count)),
        };
        if forward {
            (after..count).find(|piece| is_wanted(*piece))
        } else {
            (0..before).rev().find(|piece| is_wanted(*piece))
        }
    }

    /// Goes to the row after the last block, if there is one and the caret is before it.
    pub(super) fn go_after_last(&mut self, text: &str, column: Option<f32>) {
        let is_there = self.row_index(text) == Some(self.split.pieces.len());
        if !is_there && self.has_row_after(text) {
            self.set_caret_at_end(text);
        }
        self.column = column;
    }
}

/// Whether a text runs from right to left, by its first letter: Hebrew, Arabic and the scripts
/// beside them.
pub(super) fn is_right_to_left(text: &str) -> bool {
    let first = text.chars().find(|c| c.is_alphabetic());
    first.is_some_and(
        |c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'),
    )
}

#[cfg(test)]
pub(super) mod tests;
