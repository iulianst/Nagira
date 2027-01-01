//! What is typed, pasted and deleted in the field of an open formula, in the document.

use std::collections::HashSet;

use nagira_core::newline::{LineEnding, normalize};
use nagira_core::{ByteRange, Replacement};
use nagira_i18n::Message;
use nagira_markdown::edit::{Edited, FormulaSpot, Spot, Written};
use nagira_markdown::tex::{self, Part, PartKind, Tex};
use nagira_markdown::{PIECE_BYTES, Place, split};

use super::super::Page;
use super::drawing::Drawing;
use super::{Gone, Line, Open, on_formula};
use crate::document::Document;

impl Page {
    /// Takes what was edited in the field of the open formula into the document. Text being composed is not edited yet.
    pub(in crate::page) fn take_tex(&mut self, doc: &mut Document) {
        let Some(open) = &self.open else {
            return;
        };
        if !open.edit.is_composing() && open.edit.text != open.seen {
            let (tex, at) = (open.edit.text.clone(), open.edit.focus);
            self.write_tex(doc, &tex, at);
        }
    }

    /// Puts `new` in place of what is selected in the field.
    pub(in crate::page) fn replace_tex(&mut self, doc: &mut Document, new: &str) {
        let Some(open) = &self.open else {
            return;
        };
        let selected = open.selection();
        let at = selected.start + new.len();
        let mut tex = open.seen.clone();
        tex.replace_range(selected, new);
        self.write_tex(doc, &tex, at);
    }

    /// Pastes `new`. The signs around one whole formula go. Where the formula is one line, so do comments, since one would
    /// hide what follows it. If it is not sure what is a comment, nothing is pasted, and a note says so. In a formula of
    /// several lines that is so if a comment would hide what is behind the caret.
    pub(in crate::page) fn paste_tex(&mut self, doc: &mut Document, new: &str) {
        let new = normalize(new, LineEnding::Lf);
        let tex = without_signs(&new);
        let is_drawn = self.drawing().is_some();
        let Some(open) = &self.open else {
            return;
        };
        let selected = open.selection();
        let around = [&open.seen[..selected.start], &open.seen[selected.end..]];
        if !is_drawn && self.has_tex_lines(doc.text()) {
            if hides_text(&tex, around) {
                self.refuse_tex();
            } else {
                self.replace_tex(doc, &tex);
            }
            return;
        }
        let line = as_one_line(&tex, around).filter(|line| !hides_text(line, around));
        match line {
            Some(tex) if is_drawn => self.paste_drawn(doc, &tex),
            Some(tex) => self.replace_tex(doc, &tex),
            None => self.refuse_tex(),
        }
    }

    /// Leaves the open formula as it was before the last edit, with a note.
    pub(super) fn refuse_tex(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let (seen, selected) = (open.seen.clone(), open.selected);
        let place = open.drawing().map(|drawing| drawing.place);
        open.show(&seen, selected);
        open.go_back(place);
        open.note = Some(Message::FormulaRefused);
        self.show_panel();
        self.revision += 1;
    }

    /// Whether Enter writes a line break in the open formula.
    pub(super) fn has_tex_lines(&self, text: &str) -> bool {
        let Some(open) = &self.open else {
            return false;
        };
        if let Some(gone) = &open.gone {
            return gone.has_lines;
        }
        let has_lines = |spot: &FormulaSpot<'_>| spot.has_lines(open.first);
        self.on_formula(text, LineEnding::Lf, open.place, has_lines) == Some(true)
    }

    /// Makes `tex` the TeX of the open formula, with the caret at byte `at` of it.
    pub(super) fn write_tex(&mut self, doc: &mut Document, tex: &str, at: usize) {
        // It is out of the page while that changes, or it would be closed.
        let Some(mut open) = self.open.take() else {
            return;
        };
        let written = match &open.gone {
            Some(gone) => self.write_again(doc, &open, gone, tex, at),
            None => self.on_formula(doc.text(), doc.ending(), open.place, |spot| {
                spot.write(open.first, tex, at)
            }),
        };
        let written = written.unwrap_or(Written::Refused);
        match written {
            Written::Edited { edited, now, shown } => {
                let (tex, at) = shown.as_ref().map_or((tex, at), |(tex, at)| (tex, *at));
                open.take(tex, at);
                self.take_written(doc, open, edited, now);
            }
            Written::Emptied(edited) => {
                // A blank alone would wait in the field without being seen.
                let (tex, at) = if tex.trim().is_empty() {
                    ("", 0)
                } else {
                    (tex, at)
                };
                open.take(tex, at);
                if open.gone.is_none() {
                    self.take_out(doc, &mut open, edited);
                    open.follow_line();
                }
                self.keep_open(open);
            }
            Written::Refused => {
                self.keep_open(open);
                self.refuse_tex();
            }
        }
    }

    /// Makes the edit, after which the formula has the TeX `now`. It stays open.
    fn take_written(&mut self, doc: &mut Document, mut open: Open, edited: Edited, now: String) {
        let Edited { made, caret, kept } = edited;
        let made = doc.replace_at(made, caret);
        let made = made.filter(|(made, _)| !(made.range.is_empty() && made.text.is_empty()));
        let Some((made, caret)) = made else {
            // What was typed waits.
            if open.gone.is_none() {
                self.active.caret = caret;
            }
            self.keep_open(open);
            return;
        };
        self.update_by(doc.text(), &made, caret, None, kept);
        if let Some(place) = self.formula_at(doc.text(), caret) {
            open.place = place;
            open.written = now;
            open.gone = None;
            self.keep_open(open);
        } else {
            self.active.edit.focused |= open.edit.focused;
            self.float.inner = None;
        }
    }

    /// Makes the edit that deletes the formula, of which only its line stays.
    fn take_out(&mut self, doc: &mut Document, open: &mut Open, edited: Edited) {
        let has_lines = |spot: &FormulaSpot<'_>| spot.has_lines(open.first);
        let has_lines = self.on_formula(doc.text(), LineEnding::Lf, open.place, has_lines);
        let before = doc.text().to_owned();
        let Some((made, caret)) = doc.replace_at(edited.made, edited.caret) else {
            return;
        };
        let ByteRange { start, end } = made.range;
        open.gone = Some(Gone {
            back: Replacement {
                range: ByteRange::new(start, start + made.text.len() as u32),
                text: before[start as usize..end as usize].to_owned(),
            },
            has_lines: has_lines == Some(true),
        });
        open.written.clear();
        self.update_by(doc.text(), &made, caret, None, edited.kept);
    }

    /// What makes the formula again that is gone. It is written as if it was still there: in the text without it, its place
    /// can begin another block.
    fn write_again(
        &self,
        doc: &Document,
        open: &Open,
        gone: &Gone,
        tex: &str,
        at: usize,
    ) -> Option<Written> {
        let before = gone.back.apply(doc.text())?;
        let mut split = self.split.clone();
        split.update(&before, &gone.back);
        on_formula(&before, doc.ending(), &split, open.place, |spot| {
            spot.write_again(doc.text(), &gone.back, open.first, tex, at)
        })
    }

    /// Follows the caret that Rune moved in the field of the open formula. Returns whether it moved.
    pub(in crate::page) fn follow_tex(&mut self, text: &str) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        let selected = (open.edit.anchor, open.edit.focus);
        if open.edit.is_composing() && open.edit.text == open.seen {
            // An input method can choose another place meanwhile, but the text goes where the drawing shows it.
            if let Some(at) = open.drawing().map(|own| own.place.at as usize)
                && selected != (at, at)
            {
                open.edit.set_selection(at, at);
            }
            return false;
        }
        let is_edited = open.edit.text != open.seen;
        if is_edited || selected == open.selected {
            return false;
        }
        if open
            .drawing()
            .is_some_and(|own| own.place.at as usize != selected.1 || selected.0 != selected.1)
        {
            // An assistive tool moved the caret. The drawing shows no selection, so it has none.
            open.edit.set_caret(selected.1);
            open.follow_line();
        }
        open.selected = (open.edit.anchor, open.edit.focus);
        open.note = None;
        if open.gone.is_none() && !open.waits() {
            let place = open.place;
            let at = |spot: &FormulaSpot<'_>| spot.place(selected.1);
            if let Some(caret) = self.on_formula(text, LineEnding::Lf, place, at) {
                self.active.caret = caret;
            }
        }
        self.show_panel();
        true
    }

    /// Takes back what waits in the field and is seen. Returns whether something did.
    pub(crate) fn drop_waiting(&mut self) -> bool {
        let Some(open) = self.open.as_mut().filter(|open| open.shows_waiting()) else {
            return false;
        };
        let (written, selected) = (open.written.clone(), open.selected);
        open.show(&written, selected);
        open.note = None;
        self.show_panel();
        true
    }

    /// Whether something that is seen in the field of the open formula is not in the document.
    pub(crate) fn has_waiting(&self) -> bool {
        self.open.as_ref().is_some_and(Open::shows_waiting)
    }

    /// Selects all of the TeX.
    pub(in crate::page) fn select_tex(&mut self) {
        if let Some(open) = self.open.as_mut().filter(|open| open.drawing().is_none()) {
            open.edit.set_selection(0, open.edit.text.len());
        }
    }

    /// What is selected of the TeX. `None` without an open formula.
    pub(in crate::page) fn selected_tex(&self) -> Option<&str> {
        let open = self.open.as_ref()?;
        open.edit.text.get(open.selection())
    }

    /// Opens again the formula that was open before an undo, with this selection and with the caret at `drawn` in its
    /// drawing, if the caret is in that one. In another formula, the caret goes behind it.
    pub(in crate::page) fn restore_tex(
        &mut self,
        text: &str,
        was: Option<Open>,
        selected: (usize, usize),
        drawn: Option<tex::Place>,
    ) {
        let Some(place) = self.formula_at(text, self.caret()) else {
            return;
        };
        let Some(was) = was.filter(|open| open.place == place) else {
            self.leave_place(text, place, true);
            return;
        };
        let open = self.on_formula(text, LineEnding::Lf, place, |spot| {
            let mut open = Open::new(was.id, place, spot);
            open.first = was.first;
            open.edit.focused = was.edit.focused;
            // What opened the TeX can be the edit that is undone.
            if was.drawing().is_some() || drawn.is_none() {
                open.line = was.line;
            } else if let Some(drawing) = Drawing::new(spot.tex(), selected.1) {
                open.line = Line::Drawing(Box::new(drawing));
            }
            open.show(spot.tex(), selected);
            open.go_back(drawn);
            open
        });
        if let Some(open) = open {
            self.keep_open(open);
        }
    }
}

impl Open {
    /// Takes `tex`, which was written, as what the field has.
    fn take(&mut self, tex: &str, at: usize) {
        self.note = None;
        if self.edit.text == tex && self.edit.range() == (at, at) {
            self.see();
            self.follow_line();
        } else {
            self.show(tex, (at, at));
        }
    }
}

/// The TeX of `text` if that is one whole formula, else `text`.
fn without_signs(text: &str) -> String {
    let trimmed = text.trim();
    for [open, close] in [["\\(", "\\)"], ["\\[", "\\]"]] {
        let inner = trimmed.strip_prefix(open);
        let inner = inner.and_then(|rest| rest.strip_suffix(close));
        let inner = inner.filter(|inner| !ends_in_command(inner));
        if let Some(inner) = inner.filter(|inner| !has_sign(inner, [open, close])) {
            return without_blanks(inner).to_owned();
        }
    }
    let split = split(trimmed);
    let [piece] = split.pieces.as_slice() else {
        return text.to_owned();
    };
    let at = Spot {
        text: trimmed,
        ending: LineEnding::Lf,
        split: &split,
        piece: 0,
    };
    let formula = FormulaSpot::new(at, None, 0);
    let is_whole = |formula: &FormulaSpot<'_>| {
        let range = formula.range();
        let is_all = (range.start, range.end as usize) == (0, trimmed.len());
        // More behind the `math` would be lost.
        let info = piece.language(trimmed);
        let info = info.map_or("math", |info| {
            &trimmed[info.start as usize..info.end as usize]
        });
        piece.levels.is_empty()
            && info.trim_end() == "math"
            && (is_all || formula.signs().is_none() && piece.place == Place::Only)
    };
    let formula = formula.filter(is_whole);
    formula.map_or_else(|| text.to_owned(), |formula| formula.tex().to_owned())
}

/// Whether a comment would hide more of the second part of `around` than now, with `new` between the two. It can be one of
/// `new`, or a `\%` behind it that loses its `\`.
fn hides_text(new: &str, around: [&str; 2]) -> bool {
    let [before, behind] = around;
    let line = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
    let last = [line, new].concat();
    let last = &last[last.rfind('\n').map_or(0, |at| at + 1)..];
    let rest = behind.lines().next().unwrap_or_default();
    let seen = |before: &str| {
        let comment = next_comment(&[before, rest].concat());
        comment.map_or(rest, |at| &rest[..at.saturating_sub(before.len())])
    };
    seen(last).trim_end().len() < seen(line).trim_end().len()
}

/// Whether one of these signs is in `tex`. The bracket of `\\[2pt]` belongs to a line break.
fn has_sign(tex: &str, signs: [&str; 2]) -> bool {
    let tex = tex.replace(r"\\", "  ");
    signs.iter().any(|sign| tex.contains(sign))
}

/// `inner`, which was between signs, without the blanks at its ends. A space behind a `\` is a command.
fn without_blanks(inner: &str) -> &str {
    let inner = inner.trim_start();
    let end = inner.trim_end();
    let has_command = ends_in_command(end) && end.len() < inner.len();
    &inner[..end.len() + usize::from(has_command)]
}

/// Whether the `\` that `tex` ends with, if it does, makes a command of what follows. Behind another one it does not.
fn ends_in_command(tex: &str) -> bool {
    (tex.len() - tex.trim_end_matches('\\').len()) % 2 == 1
}

/// `new` in one line and without its comments, to go between the two parts of `around`. `None` if it has a `%` that is not
/// surely a comment, or if something else would go with one.
///
/// A `%` can be a sign of an address or a file name, and only who knows all commands before it can tell. So all of the TeX
/// has to be one that the reader understands: it takes none in which a `%` without a `\` is anything else. With more than a
/// piece of the page can have, no formula is shown.
pub(super) fn as_one_line(new: &str, around: [&str; 2]) -> Option<String> {
    let [before, behind] = around;
    // A `\` before it can make a comment of a `\%`.
    if next_comment(new).is_none() && !(ends_in_command(before) && new.contains('%')) {
        return Some(joined(new));
    }
    if new.len() > PIECE_BYTES {
        return None;
    }
    // A comment of the text around would hide what is pasted.
    let read = |new: &str| letters(&[before, new, behind].concat());
    let line = joined(&without_comments(new));
    // A comment at its end goes no further.
    let last = &new[new.rfind('\n').map_or(0, |at| at + 1)..];
    let end = next_comment(last).map_or("", |_| "\n");
    let is_whole = read(&[new, end].concat())? == read(&line)?;
    is_whole.then_some(line)
}

/// All that can be seen of `tex`, by its parts: no comments, and blanks only within `\text`, each as one space. `None` for TeX that the reader does not understand, or where a
/// comment is in a piece that it does not look into.
fn letters(tex: &str) -> Option<Vec<(PartKind, String)>> {
    let read = Tex::read(tex)?;
    let places: HashSet<tex::Place> = read.places().collect();
    // What is in the boxes of a part comes by itself.
    let own = |part: &Part| {
        let mut source = String::new();
        let mut at = part.range.start;
        for id in &part.boxes {
            let inner = read.boxes()[id.index()].range;
            source.push_str(&tex[at as usize..inner.start as usize]);
            at = inner.end;
        }
        source.push_str(&tex[at as usize..part.range.end as usize]);
        let mut own: String = without_comments(&source).split_whitespace().collect();
        // There is a place behind a blank only if it can be seen.
        let end = tex::Place {
            at: part.range.end,
            within: part.within,
        };
        if part.kind == PartKind::Space && places.contains(&end) {
            own.push(' ');
        }
        own
    };
    let parts = read.parts().iter();
    // The engine gives these to other readers, such as the one of chemistry.
    let has_comment = |part: &Part| {
        let source = &tex[part.range.start as usize..part.range.end as usize];
        part.kind == PartKind::Whole && next_comment(source).is_some()
    };
    if parts.clone().any(has_comment) {
        return None;
    }
    let parts = parts.map(|part| (part.kind, own(part)));
    Some(
        parts
            .filter(|(_, own): &(_, String)| !own.is_empty())
            .collect(),
    )
}

/// The lines of `tex` in one, but for blank ones.
fn joined(tex: &str) -> String {
    if !tex.contains('\n') {
        return tex.to_owned();
    }
    let mut out = String::with_capacity(tex.len());
    for line in tex.split_inclusive('\n') {
        if line.trim().is_empty() {
            continue;
        }
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        let words = line.trim_end_matches('\n');
        out.push_str(words);
        // A `\` before a line break is the same as before a space.
        if words.len() < line.len() && ends_in_command(words) {
            out.push(' ');
        }
    }
    out
}

/// `tex` without its comments, where each `%` without a `\` is one. The line break of a comment belongs to it.
fn without_comments(tex: &str) -> String {
    let mut out = String::with_capacity(tex.len());
    let mut rest = tex;
    while let Some(at) = next_comment(rest) {
        out.push_str(&rest[..at]);
        let end = rest[at..].find('\n').map_or(rest.len(), |end| at + end + 1);
        rest = &rest[end..];
        // The comment also ended the name of a command.
        if ends_in_name(&out) && rest.starts_with(is_in_name) {
            out.push(' ');
        }
    }
    out + rest
}

/// Where the first `%` of `tex` is that has no `\` of its own.
pub(super) fn next_comment(tex: &str) -> Option<usize> {
    let mut signs = tex.match_indices('%').map(|(at, _)| at);
    signs.find(|at| !ends_in_command(&tex[..*at]))
}

/// Whether `tex` ends with the name of a command.
fn ends_in_name(tex: &str) -> bool {
    let before = tex.trim_end_matches(is_in_name);
    before.len() < tex.len() && ends_in_command(before)
}

/// Whether the name of a command can have `sign`. The engine takes an `@` for a letter there.
fn is_in_name(sign: char) -> bool {
    sign.is_ascii_alphabetic() || sign == '@'
}
