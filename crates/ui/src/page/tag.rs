//! The open tag of code: the field with what follows its fence, and the keys that it has of its own.

use std::sync::Arc;

use nagira_core::history::StepKind;
use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_markdown::edit::{Edited, Kept};
use nagira_markdown::{Piece, language_name};
use rune::{Key, KeyEvent, Tx};

use super::keys::Press;
use super::selected::Selected;
use super::{Active, Page, Where, near};
use crate::State;
use crate::document::Document;

/// What the keys of the open tag bring back.
#[derive(Clone, Debug)]
pub(super) struct Tag {
    /// What followed the fence when the tag was opened.
    before: Arc<str>,
    /// What follows the fence now. Nothing else in the document has changed since the tag was opened, so with `before`
    /// there it is as it was.
    info: ByteRange,
}

impl Tag {
    /// The tag after `made`. `None` if that is not only for what follows the fence.
    pub(super) fn after(self, made: &Replacement) -> Option<Self> {
        let ByteRange { start, end } = self.info;
        let is_inside = start <= made.range.start && made.range.end <= end;
        let len = made.range.end - made.range.start;
        is_inside.then(|| Self {
            info: ByteRange::new(start, end - len + made.text.len() as u32),
            ..self
        })
    }
}

/// Opens the tag of the block `id`, once the text being composed is written. That can give the block another id, so its
/// fence is found again: the one with the same number, if there are as many as before and the same follows it.
pub(super) fn open_tag(s: &mut State, tx: &mut Tx, id: BlockId) {
    let pressed = s.on_page(|page, doc| {
        let fences: Vec<_> = page.fences(doc.text()).collect();
        let number = fences.iter().position(|(other, _)| *other == id)?;
        Some((number, fences.len(), fences[number].1.to_owned()))
    });
    let Some((number, count, info)) = pressed.flatten() else {
        return;
    };
    s.when_written(tx, move |s, _| {
        s.on_page(|page, doc| {
            let fences: Vec<_> = page.fences(doc.text()).collect();
            if let Some((id, own)) = fences.get(number)
                && fences.len() == count
                && *own == info
            {
                let id = *id;
                page.open_tag(doc.text(), id);
            }
        });
    });
}

impl Page {
    /// Puts the caret in the tag of the block that starts with the piece `id`, and selects the name.
    pub(super) fn open_tag(&mut self, text: &str, id: BlockId) {
        let piece = self.ids.iter().position(|other| *other == id);
        let Some((piece, language)) =
            piece.and_then(|piece| Some((piece, self.info(text, piece)?)))
        else {
            return;
        };
        let info = &text[language.start as usize..language.end as usize];
        let name = language_name(info).unwrap_or(0..0);
        let [anchor, caret] = [name.start, name.end].map(|at| language.start + at as u32);
        self.go_to(text, Where::Language(piece), caret);
        self.select(text, Selected { anchor, caret });
        self.take_focus();
    }

    /// Looks at the tag with the caret, after each move and each edit. A tag that is not where the one before is, is a
    /// new one, and so is one that was left.
    pub(super) fn see_tag(&mut self, text: &str) {
        let known = self.tag.take();
        let info = self.active.place.piece().filter(|_| self.is_on_fence(text));
        self.tag = info.and_then(|piece| self.info(text, piece)).map(|info| {
            let known = known.filter(|tag| tag.info == info);
            known.unwrap_or_else(|| Tag {
                before: self.active.field.text.as_str().into(),
                info,
            })
        });
    }

    /// Does `change`, which changes only what is around blocks: boxes, numbers, items, quotes and indents. If the same
    /// fence has the caret after it, its tag stays as it was, also with what is selected in it.
    pub(super) fn keep_tag(
        &mut self,
        doc: &mut Document,
        change: impl FnOnce(&mut Self, &mut Document),
    ) {
        let Some(old) = self.tag.clone() else {
            change(self, doc);
            return;
        };
        let text = doc.text();
        let fence = self.count_fences(text);
        let shown = self.active.field.text.clone();
        let selected = self.selected.is_none().then(|| self.ends());
        change(self, doc);
        let text = doc.text();
        let is_same = self.count_fences(text) == fence && self.active.field.text == shown;
        let Some(info) = self.tag.as_ref().map(|tag| tag.info).filter(|_| is_same) else {
            return;
        };
        self.tag = Some(Tag {
            before: old.before,
            info,
        });
        if let Some(Selected { anchor, caret }) = selected {
            let [anchor, caret] = [anchor, caret].map(|at| at - old.info.start + info.start);
            self.select(text, Selected { anchor, caret });
        }
    }

    /// The first piece of each block with a fence, and what follows that.
    fn fences<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (BlockId, &'a str)> {
        let pieces = self.split.pieces.iter().zip(&self.ids);
        pieces.filter_map(|(piece, id)| {
            let info = piece.language(text)?;
            Some((*id, &text[info.start as usize..info.end as usize]))
        })
    }

    /// How many fences are above the caret, and how many there are.
    fn count_fences(&self, text: &str) -> (usize, usize) {
        let own = self.active.place.piece().unwrap_or_default();
        let (above, below) = self.split.pieces.split_at(own.min(self.split.pieces.len()));
        let count = |pieces: &[Piece]| {
            let fences = pieces.iter().filter(|piece| piece.language(text).is_some());
            fences.count()
        };
        (count(above), count(above) + count(below))
    }

    /// The start of the code, for a caret left of what follows its fence, as at the start of a document. A fence without
    /// a line below it keeps the caret.
    pub(super) fn past_fence(&self, text: &str, caret: u32) -> u32 {
        let caret = near(text, caret);
        let Where::Language(piece) = self.place_of(text, caret) else {
            return caret;
        };
        let is_left = self.info(text, piece).is_some_and(|at| caret < at.start);
        if is_left && !self.is_last_line(text, piece) {
            self.code_start(text, piece)
        } else {
            caret
        }
    }

    /// Handles a key in the open tag, before the keys of text. Returns whether nothing is left to do.
    pub(super) fn tag_key(&mut self, doc: &mut Document, ev: &KeyEvent, is_all: bool) -> bool {
        let Some(piece) = self.old_tag(doc.text()) else {
            let is_new = self.selected.is_none() && self.is_on_new_fence(doc.text());
            if is_new && ev.key == Key::Escape {
                self.bring_back(doc, |_, _| ());
                return true;
            }
            return false;
        };
        let has_selection = !self.ends().range().is_empty();
        let has_mods = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt;
        match ev.key {
            _ if is_all => self.select_tag(doc.text()),
            Key::Escape => self.bring_back(doc, |page, text| page.leave_tag(text, piece)),
            // The keys of text do nothing with these.
            Key::Enter | Key::Tab if has_mods => return false,
            Key::Tab if ev.mods.shift => {}
            Key::Enter | Key::Tab => self.enter_code(doc),
            Key::Backspace
                if !has_selection
                    && self.is_at_edge(false)
                    && !self.is_last_line(doc.text(), piece) => {}
            _ => return false,
        }
        true
    }

    /// What of `new` can take the place of `range` in the open tag: its first line, if the fence is still the same with
    /// it. `None` if nothing can. Elsewhere, and on the line of a fence just typed, it is all of it.
    pub(super) fn fits_tag<'a>(
        &self,
        text: &str,
        range: ByteRange,
        new: &'a str,
    ) -> Option<&'a str> {
        let Some(info) = self.old_tag(text).and_then(|piece| self.info(text, piece)) else {
            return Some(new);
        };
        let line = new.split(['\r', '\n']).next().unwrap_or_default();
        let above = text.get(info.start as usize..range.start as usize)?;
        let below = text.get(range.end as usize..info.end as usize)?;
        let mark = text[..info.start as usize].chars().next_back()?;
        let first = [above, line, below]
            .iter()
            .find_map(|part| part.chars().next());
        let is_refused = line.is_empty() && !new.is_empty()
            || first == Some(mark)
            || mark == '`' && line.contains(mark);
        (!is_refused).then_some(line)
    }

    /// The piece whose tag is open, if its fence was not just typed.
    fn old_tag(&self, text: &str) -> Option<usize> {
        let Where::Language(piece) = self.active.place else {
            return None;
        };
        let is_open = self.tag.is_some() && self.selected.is_none() && self.kept.above.is_none();
        (is_open && !self.is_on_new_fence(text)).then_some(piece)
    }

    /// Where what follows the fence of a piece is.
    pub(super) fn info(&self, text: &str, piece: usize) -> Option<ByteRange> {
        self.split.pieces.get(piece)?.language(text)
    }

    /// Whether no line follows the one of the fence in its block. Then the code has no place for the caret.
    fn is_last_line(&self, text: &str, piece: usize) -> bool {
        let info = self.info(text, piece);
        info.is_some_and(|info| self.code_start(text, piece) <= info.end)
    }

    fn select_tag(&mut self, text: &str) {
        let Active { origin, field, .. } = &self.active;
        if let Some(ByteRange { start, end }) = origin.whole(field) {
            let (anchor, caret) = (start, end);
            self.select(text, Selected { anchor, caret });
        }
    }

    /// Goes to the start of the code, with a line for it if it has none.
    fn enter_code(&mut self, doc: &mut Document) {
        self.recorded(doc, StepKind::LineBreak, |page, doc| {
            page.unselect(doc.text());
            page.press(doc, Press::Enter);
        });
    }

    /// Goes to the start of the code. A fence without a line below it keeps the caret.
    fn leave_tag(&mut self, text: &str, piece: usize) {
        if !self.is_last_line(text, piece) {
            self.set_caret(text, self.code_start(text, piece));
        }
    }

    /// Writes what followed the fence when the tag was opened, if that changed, with nothing selected. `then` is part of
    /// the same step.
    fn bring_back(&mut self, doc: &mut Document, then: impl FnOnce(&mut Self, &str)) {
        let before = self.tag.as_ref().map(|tag| tag.before.clone());
        let before = before.filter(|before| **before != self.active.field.text);
        self.recorded(doc, StepKind::Other, |page, doc| {
            page.unselect(doc.text());
            let whole = page.active.origin.whole(&page.active.field);
            if let Some((before, range)) = before.zip(whole) {
                let edited = Edited {
                    made: Replacement {
                        range,
                        text: before.as_ref().to_owned(),
                    },
                    caret: range.start + before.len() as u32,
                    kept: Kept::default(),
                };
                page.make(doc, Some(edited));
            }
            then(page, doc.text());
        });
    }
}

#[cfg(test)]
mod escape_tests;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
