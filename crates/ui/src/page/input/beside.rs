//! What the keys delete in Edit mode where Rune, which knows only what is hidden, would take something else.

use nagira_core::ByteRange;
use nagira_markdown::PieceKind;
use nagira_render::{Field, UnitKind};
use rune::{Key, KeyEvent, KeyPlatform};

use crate::page::pictures::{concealed, edit_of};
use crate::page::reading::with_units;
use crate::page::{Active, Page};

impl Page {
    /// What of the document a key deletes, if [`Page::seen_beside`] says it. `None` leaves the key to Rune, and to the rules for a
    /// selection over several blocks if there is one.
    pub(in crate::page) fn next_shown(
        &self,
        text: &str,
        ev: &KeyEvent,
        forward: bool,
        platform: KeyPlatform,
    ) -> Option<ByteRange> {
        if self.selected.is_some() {
            return None;
        }
        if let Some(range) = self.sign_in_formula(text, forward) {
            return Some(range);
        }
        let range = self.seen_beside(ev, forward, platform)?;
        let range = with_units(range, &self.active.field, forward);
        self.active.origin.range(range)
    }

    /// The sign of `text` beside a caret that is inside a formula which is not open. A `$` typed before text can make one,
    /// and Backspace takes that `$` again. The field of a cell does not have the signs, only a place for each byte.
    fn sign_in_formula(&self, text: &str, forward: bool) -> Option<ByteRange> {
        let field = &self.active.field;
        let caret = self.caret();
        let at = self.active.origin.byte(caret, field.text.len())? as u32;
        let is_around = |range: ByteRange| range.start < at && at < range.end;
        let mut units = field.units.iter();
        units.find(|unit| matches!(unit.kind, UnitKind::Math { .. }) && is_around(unit.range))?;
        let is_cell = self.active_cell().is_some();
        // What begins the next line, as in a quote, is not in the field, and goes with the line break.
        let (source, at) = if is_cell {
            (text, caret)
        } else {
            (field.text.as_str(), at)
        };
        let (before, behind) = source.split_at_checked(at as usize)?;
        // Without its `\`, a `|` would end the cell.
        let pair = if is_cell { r"\|" } else { "\r\n" };
        let range = if forward {
            let sign = behind.chars().next()?.len_utf8();
            let length = if behind.starts_with(pair) { 2 } else { sign };
            ByteRange::new(at, at + length as u32)
        } else {
            let sign = before.chars().next_back()?.len_utf8();
            let length = if before.ends_with(pair) { 2 } else { sign };
            ByteRange::new(at - length as u32, at)
        };
        if is_cell {
            Some(range)
        } else {
            self.active.origin.range(range)
        }
    }

    /// What the key `ev` deletes of the field, where that is not what Rune would take.
    ///
    /// **Invariant:** there are three such cases. Hidden marks, or the hidden rest of an escape, are right at the caret of the field:
    /// Rune can go to their other side, or take them for a character. Or the key takes a space before a line break that is
    /// not seen. Or the field has a drawn formula: there Rune moves the caret within hidden text. The range is in the text and right at that caret, with nothing between but what is hidden. In all else,
    /// this is `None`.
    fn seen_beside(
        &self,
        ev: &KeyEvent,
        forward: bool,
        platform: KeyPlatform,
    ) -> Option<ByteRange> {
        let shown = &self.active.field;
        let all_hidden = concealed(shown);
        // The place in the document counts only if nothing that is seen is between it and the caret of the field, as with an image.
        let drawn = self.active.edit.range().1 as u32;
        let place = self.active.origin.byte(self.caret(), shown.text.len())? as u32;
        let (first, last) = (place.min(drawn), place.max(drawn));
        let is_same = all_hidden
            .iter()
            .any(|it| it.start <= first && last <= it.end);
        let caret = if is_same { place } else { drawn };
        let is_around = |range: ByteRange| range.start < caret && caret < range.end;
        let mut breaks = shown.units.iter().filter(|it| it.kind == UnitKind::Break);
        // Rune takes a line break as a whole.
        if breaks.any(|it| is_around(it.range)) {
            return None;
        }
        let piece = self.active.place.field_piece()?;
        // No other block has spaces before a line break that are not seen.
        let has_ends = matches!(
            self.split.pieces[piece].kind,
            PieceKind::Paragraph | PieceKind::Heading(_)
        );
        // Backspace goes past a space of the file that is not seen, but not past one that was typed. With a whole word it goes too.
        let caret_place = self.active.origin.place(caret as usize)?;
        let is_typed = self.left.is_typed_space(caret_place);
        let is_word = ev.key == Key::Backspace && (ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
        let takes_end = has_ends && (forward || is_typed || is_word);
        let with_ends = takes_end.then(|| with_line_ends(shown));
        let field = with_ends.as_ref().unwrap_or(shown);
        let hidden = concealed(field);
        let beside = hidden
            .iter()
            .find(|hidden| hidden.start <= caret && caret <= hidden.end);
        let at = beside.map_or(caret, |it| if forward { it.end } else { it.start });
        let range = taken_at(field, at, ev, forward, platform)?;
        let has_space = || {
            let hides = |hidden: &[ByteRange], at| hidden.iter().any(|it| it.contains(at));
            (range.start..range.end).any(|at| hides(&all_hidden, at) && !hides(&hidden, at))
        };
        (beside.is_some() || has_space() || self.active.has_drawn()).then_some(range)
    }

    /// What to delete of the field, where Rune took `gone` out of it with nothing selected. If that was only hidden text
    /// beside the caret, the character behind that is meant.
    pub(super) fn taken_by_rune(&self, gone: ByteRange) -> ByteRange {
        let Active { field, placed, .. } = &self.active;
        let is_forward = gone.start as usize >= *placed;
        let gone = with_units(gone, field, is_forward);
        let is_all_in = |it: &ByteRange| it.start <= gone.start && gone.end <= it.end;
        let hidden = concealed(field).into_iter().find(is_all_in);
        let beside = hidden.and_then(|hidden| {
            let (at, key) = if is_forward {
                (hidden.end, Key::Delete)
            } else {
                (hidden.start, Key::Backspace)
            };
            taken_at(field, at, &key.into(), is_forward, KeyPlatform::current())
        });
        beside.map_or(gone, |beside| with_units(beside, field, is_forward))
    }
}

/// What the key `ev` takes out of `field` with the caret at `at`. `None` if that is nothing, or not in one part right at `at`.
fn taken_at(
    field: &Field,
    at: u32,
    ev: &KeyEvent,
    forward: bool,
    platform: KeyPlatform,
) -> Option<ByteRange> {
    let mut edit = edit_of(field, &[]);
    edit.set_caret(at as usize);
    if edit.range().1 != at as usize {
        return None;
    }
    edit.key_in_on(ev, None, platform);
    let length = field.text.len().checked_sub(edit.text.len())? as u32;
    let start = if forward { at } else { at.checked_sub(length)? };
    let end = start + length;
    let above = field.text.get(..start as usize)?;
    let below = field.text.get(end as usize..)?;
    let is_there = edit.text.strip_prefix(above) == Some(below);
    (length > 0 && is_there).then(|| ByteRange::new(start, end))
}

/// `field` with the spaces before its line breaks, which are hidden as in Read mode, for a key that takes one of them as any other
/// space.
fn with_line_ends(field: &Field) -> Field {
    let mut field = field.clone();
    let mut last = 0;
    for unit in &field.units {
        let (start, end) = (unit.range.start, unit.range.end);
        if unit.kind == UnitKind::Break {
            let before = &field.text[last as usize..start as usize];
            let words = last + before.trim_end_matches([' ', '\t']).len() as u32;
            for hidden in &mut field.hidden {
                if hidden.start < start && words < hidden.end {
                    hidden.end = hidden.start.max(words);
                }
            }
        }
        last = end;
    }
    field
}
