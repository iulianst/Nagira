//! The keys and the text for the caret in a drawn formula.

use std::mem::replace;

use nagira_core::Replacement;
use nagira_core::history::StepKind;
use nagira_markdown::tex::{
    BoxId, Deletion, Place, Script, Tex, TexEdited, begin_name, delete, delete_part, fraction,
    insert, script, type_sign,
};
use rune::{Key, KeyEvent, LiveRegion, Tx};

use super::super::Page;
use super::super::input::Input;
use super::super::vertical::find_caret;
use super::Line;
use super::drawing::box_name;
use super::keys::close;
use super::places::beside;
use crate::State;
use crate::document::Document;

/// How many bytes are read at the most for a text that is put in sign by sign. This many take about 100 ms.
const MOST_READ: usize = 4_000_000;

/// Handles a key for the caret in a drawing. Text and what an input method composes go into the field.
pub(super) fn drawing_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let platform = tx.key_platform();
    let has_command = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt;
    // AltGr, and Option on a Mac, type text too.
    let is_text = matches!(ev.key, Key::Text(_)) && !ev.is_command_chord_on(platform);
    // Of the shortcuts, the field itself would only select all. A paste comes back as its own event.
    let is_other = matches!(
        ev.key,
        Key::Command(_) | Key::Insert | Key::Function(_) | Key::ContextMenu
    );
    if is_text || is_other && ev.edit_command_on(platform) != Some('a') {
        return false;
    }
    let before = box_of(s);
    match ev.key {
        Key::Escape => close(s, tx, true),
        Key::Enter if !has_command && !tx.key_repeat() => close(s, tx, true),
        Key::Backspace if !has_command => take(s, tx, false),
        Key::Delete if !has_command => take(s, tx, true),
        // The drawing has no selection yet.
        Key::Left | Key::Right | Key::Home | Key::End if has_command || ev.mods.shift => {}
        Key::Left => step(s, tx, false, Tex::previous),
        Key::Right => step(s, tx, true, Tex::next),
        Key::Tab if !has_command => {
            let forward = !ev.mods.shift;
            step(s, tx, forward, |read, place| read.next_box(place, forward));
        }
        Key::Home => step(s, tx, false, |read, place| Some(edge(read, place, false))),
        Key::End => step(s, tx, true, |read, place| Some(edge(read, place, true))),
        Key::Up | Key::Down if !has_command && !ev.mods.shift => {
            let is_up = ev.key == Key::Up;
            if !to_line(s, is_up) && !waits_in_box(s) {
                close(s, tx, !is_up);
                if let Some(page) = &s.page {
                    find_caret(tx, page.active_target(), ev.clone());
                }
            }
        }
        _ => {}
    }
    tell_box(s, tx, before);
    true
}

/// The box with the caret of the drawing.
pub(in crate::page) fn box_of(s: &State) -> Option<BoxId> {
    let drawing = s.page.as_ref()?.drawing()?;
    Some(drawing.place.within)
}

/// Tells assistive tools the name of the box with the caret, if that was in the box `before`.
pub(in crate::page) fn tell_box(s: &State, tx: &mut Tx, before: Option<BoxId>) {
    let after = box_of(s);
    if after.is_some()
        && before != after
        && let Some(name) = box_name(s)
    {
        tx.announce(name, LiveRegion::Polite);
    }
}

/// Whether the caret is in a box of a part, and it is not known yet what is above and below that.
fn waits_in_box(s: &State) -> bool {
    let drawing = s.page.as_ref().and_then(Page::drawing);
    drawing.is_some_and(|own| own.places().is_none() && own.place.within != BoxId::ALL)
}

/// Puts the caret where `to` says, or out of the formula.
fn step(s: &mut State, tx: &mut Tx, forward: bool, to: impl FnOnce(&Tex, Place) -> Option<Place>) {
    let drawing = s.page.as_ref().and_then(Page::drawing);
    let place = drawing.and_then(|drawing| to(drawing.read(), drawing.place));
    match place {
        Some(place) => go(s, place),
        None => close(s, tx, forward),
    }
}

fn go(s: &mut State, place: Place) {
    s.on_page(|page, doc| {
        if let Some(drawing) = page.drawing_mut() {
            drawing.go(place);
        }
        page.put_in_place();
        if page.follow_tex(doc.text()) {
            doc.end_run();
        }
    });
}

/// The start or the end of the box of `place`, or of the formula if `place` is that already.
fn edge(read: &Tex, place: Place, is_end: bool) -> Place {
    let edge_of = |within: BoxId| {
        let mut own = read.places().filter(|place| place.within == within);
        let edge = if is_end { own.last() } else { own.next() };
        edge.unwrap_or(place)
    };
    let own = edge_of(place.within);
    if own == place {
        edge_of(BoxId::ALL)
    } else {
        own
    }
}

/// Goes to the box above or below. Returns whether there is one.
fn to_line(s: &mut State, is_up: bool) -> bool {
    let place = s.page.as_ref().and_then(Page::drawing).and_then(|drawing| {
        let x = drawing.caret().x;
        beside(drawing.read(), drawing.places()?, drawing.place, is_up, x)
    });
    place.map(|place| go(s, place)).is_some()
}

/// Backspace, or Delete if `forward`.
fn take(s: &mut State, tx: &mut Tx, forward: bool) {
    let is_repeat = tx.key_repeat();
    s.on_page(|page, doc| {
        let Some((tex, drawing)) = page.drawn() else {
            return;
        };
        let (read, place) = (drawing.read(), drawing.place);
        let made = match drawing.chosen {
            // Held down, it stops there.
            Some(_) if is_repeat => return,
            Some(part) => delete_part(tex, read, part).map(Deletion::Edited),
            None => Some(delete(tex, read, place, forward)),
        };
        match made {
            Some(Deletion::Edited(edited)) => {
                let tex = tex.to_owned();
                page.recorded(doc, StepKind::Deletion, |page, doc| {
                    page.write_drawn(doc, &tex, &edited);
                });
            }
            Some(Deletion::Select(part)) => {
                if let Some(drawing) = page.drawing_mut() {
                    drawing.chosen = Some(part);
                }
                page.revision += 1;
            }
            Some(Deletion::Nothing) | None => {}
        }
    });
}

impl Page {
    /// The TeX of the open formula and the caret in its drawing.
    fn drawn(&self) -> Option<(&str, &super::drawing::Drawing)> {
        let open = self.open.as_ref()?;
        Some((&open.seen, open.drawing()?))
    }

    /// Types what Rune put into the field, in the box with the caret. Returns whether it was put in at the caret of a
    /// drawing: what an assistive tool sets is TeX.
    pub(in crate::page) fn take_drawn(&mut self, doc: &mut Document) -> bool {
        let Some(open) = &self.open else {
            return false;
        };
        if matches!(open.line, Line::Emptied) {
            return self.take_first(doc);
        }
        let Some(drawing) = open.drawing() else {
            return false;
        };
        if open.edit.is_composing() || open.edit.text == open.seen {
            return true;
        }
        let at = drawing.place.at as usize;
        let (before, behind) = open.seen.split_at(at);
        let new = open.edit.text.strip_prefix(before);
        let Some(new) = new.and_then(|rest| rest.strip_suffix(behind)) else {
            return false;
        };
        let (tex, new) = (open.seen.clone(), new.to_owned());
        if new == " " && self.leave_box(doc) {
            return true;
        }
        let Some(drawing) = self.drawing() else {
            return false;
        };
        if new == "\\"
            && let Some((made, at)) = begin_name(&tex, drawing.read(), drawing.place)
        {
            self.write_name(doc, &tex, &made, at as usize);
            return true;
        }
        match typed(&tex, drawing.read(), drawing.place, &new) {
            Some(edited) => self.write_drawn(doc, &tex, &edited),
            None => self.refuse_tex(),
        }
        true
    }

    /// Makes the edit of `tex` that puts a `\` before byte `at`. The drawing takes no names yet, so the caret goes on in
    /// the TeX.
    fn write_name(&mut self, doc: &mut Document, tex: &str, made: &Replacement, at: usize) {
        let Some((new, open)) = made.apply(tex).zip(self.open.as_mut()) else {
            return;
        };
        let line = replace(&mut open.line, Line::Tex);
        doc.end_run();
        self.write_tex(doc, &new, at);
        if let Some(open) = self.open.as_mut().filter(|open| open.note.is_some()) {
            // It was refused.
            open.line = line;
        }
        self.show_panel();
    }

    /// Types what Rune put into the field of a formula that was emptied in its drawing, as it is typed in the drawing.
    /// Returns whether it was typed.
    fn take_first(&mut self, doc: &mut Document) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        let (tex, new) = (&open.seen, &open.edit.text);
        if open.edit.is_composing() {
            return false;
        }
        if !tex.is_empty() || new.contains('\\') {
            // The drawing takes no line break and no name yet.
            open.line = Line::Tex;
            return false;
        }
        if new.trim().is_empty() {
            open.show("", (0, 0));
            return true;
        }
        let read = Tex::read(tex);
        let edited = read.and_then(|read| typed(tex, &read, read.places().next()?, new));
        match edited {
            Some(edited) => self.write_drawn(doc, "", &edited),
            None => self.refuse_tex(),
        }
        true
    }

    /// Space leaves the box, to behind what the box is of. At the end of the formula it leaves that, and is a space in the
    /// text. Within a text it is one there: then this returns false.
    fn leave_box(&mut self, doc: &mut Document) -> bool {
        let Some((tex, drawing)) = self.drawn() else {
            return false;
        };
        let (read, place) = (drawing.read(), drawing.place);
        if read.boxes()[place.within.index()].is_text {
            return false;
        }
        let owner = read
            .parts()
            .iter()
            .find(|part| part.boxes.contains(&place.within));
        let to = owner.map(|part| Place {
            at: part.range.end,
            within: part.within,
        });
        // A blank at the end has no place behind it.
        let is_end = read.next(place).is_none();
        let tex = tex.to_owned();
        if let Some(open) = &mut self.open {
            open.show(&tex, (place.at as usize, place.at as usize));
        }
        if let Some(to) = to {
            if let Some(drawing) = self.drawing_mut() {
                drawing.go(to);
            }
            self.put_in_place();
            self.follow_tex(doc.text());
        } else if is_end {
            self.close_formula(doc.text(), true);
            if self.own_drawn().is_none() {
                self.replace_selected(doc, " ", Input::Typed);
            }
        } else if let Some(drawing) = self.drawing_mut() {
            drawing.go(place);
        }
        true
    }

    /// Puts pasted TeX at the caret of the drawing, if all of it can still be edited there. Within a text it is words, as if
    /// they were typed.
    pub(super) fn paste_drawn(&mut self, doc: &mut Document, new: &str) {
        let Some((tex, drawing)) = self.drawn() else {
            return;
        };
        let (read, place) = (drawing.read(), drawing.place);
        let edited = if read.boxes()[place.within.index()].is_text {
            typed(tex, read, place, new)
        } else if new.contains('¦') {
            // The sign for a box in a template.
            None
        } else {
            insert(tex, read, place, None, new)
        };
        let tex = tex.to_owned();
        match edited {
            Some(edited) => self.write_drawn(doc, &tex, &edited),
            None => self.refuse_tex(),
        }
    }

    /// Writes an edit of `tex`, the TeX of the open formula, and puts the caret in its box.
    fn write_drawn(&mut self, doc: &mut Document, tex: &str, edited: &TexEdited) {
        let TexEdited { made, place } = edited;
        let Some(new) = made.apply(tex) else {
            return;
        };
        self.write_tex(doc, &new, place.at as usize);
        let is_there = self.drawn().is_some_and(|(tex, drawing)| {
            tex == new && drawing.read().places().any(|own| own == *place)
        });
        if let Some(drawing) = self.drawing_mut().filter(|_| is_there) {
            drawing.go(*place);
            self.put_in_place();
        }
    }
}

/// `tex` with `new` typed at `place`, sign by sign, as one edit. `None` too if there is so much of both that it would take
/// long: all is read again for each sign.
fn typed(tex: &str, read: &Tex, place: Place, new: &str) -> Option<TexEdited> {
    let count = new.chars().count();
    if count > 1 && count.saturating_mul(tex.len() + new.len()) > MOST_READ {
        return None;
    }
    let (mut now, mut read, mut place) = (tex.to_owned(), read.clone(), place);
    for sign in new.chars() {
        let edited = match sign {
            '/' => fraction(&now, &read, place),
            '^' => script(&now, &read, place, Script::Power),
            '_' => script(&now, &read, place, Script::Index),
            _ => type_sign(&now, &read, place, sign),
        }?;
        now = edited.made.apply(&now)?;
        read = Tex::read(&now)?;
        place = edited.place;
    }
    let made = Replacement {
        range: nagira_core::ByteRange::new(0, tex.len() as u32),
        text: now,
    };
    Some(TexEdited { made, place })
}
