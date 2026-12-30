//! What is typed, pasted and deleted in the field of an open formula, in the document.

use nagira_core::newline::{LineEnding, normalize};
use nagira_core::{ByteRange, Replacement};
use nagira_i18n::Message;
use nagira_markdown::edit::{Edited, FormulaSpot, Spot, Written};
use nagira_markdown::{Place, split};

use super::super::Page;
use super::{Gone, Open, on_formula};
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
    /// hide what follows it.
    pub(in crate::page) fn paste_tex(&mut self, doc: &mut Document, new: &str) {
        let new = normalize(new, LineEnding::Lf);
        let tex = without_signs(&new);
        if self.has_tex_lines(doc.text()) {
            self.replace_tex(doc, &tex);
        } else {
            self.replace_tex(doc, &as_one_line(&tex));
        }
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
    fn write_tex(&mut self, doc: &mut Document, tex: &str, at: usize) {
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
                open.take(tex, at);
                if open.gone.is_none() {
                    self.take_out(doc, &mut open, edited);
                }
                self.keep_open(open);
            }
            Written::Refused => {
                let (seen, selected) = (open.seen.clone(), open.selected);
                open.show(&seen, selected);
                open.note = Some(Message::FormulaRefused);
                self.keep_open(open);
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
        let is_edited = open.edit.text != open.seen || open.edit.is_composing();
        if is_edited || selected == open.selected {
            return false;
        }
        open.selected = selected;
        open.note = None;
        if open.gone.is_none() && !open.waits() {
            let place = open.place;
            let at = |spot: &FormulaSpot<'_>| spot.place(selected.1);
            if let Some(caret) = self.on_formula(text, LineEnding::Lf, place, at) {
                self.active.caret = caret;
            }
        }
        true
    }

    /// Takes back what waits in the field. Returns whether something did.
    pub(crate) fn drop_waiting(&mut self) -> bool {
        let Some(open) = self.open.as_mut().filter(|open| open.waits()) else {
            return false;
        };
        let (written, selected) = (open.written.clone(), open.selected);
        open.show(&written, selected);
        open.note = None;
        true
    }

    /// Whether something in the field of the open formula is not in the document.
    pub(crate) fn has_waiting(&self) -> bool {
        self.open.as_ref().is_some_and(Open::waits)
    }

    /// Selects all of the TeX.
    pub(in crate::page) fn select_tex(&mut self) {
        if let Some(open) = &mut self.open {
            open.edit.set_selection(0, open.edit.text.len());
        }
    }

    /// What is selected of the TeX. `None` without an open formula.
    pub(in crate::page) fn selected_tex(&self) -> Option<&str> {
        let open = self.open.as_ref()?;
        open.edit.text.get(open.selection())
    }

    /// Opens again the formula that was open before an undo, with this selection, if the caret is in that one. In another
    /// formula, the caret goes behind it.
    pub(in crate::page) fn restore_tex(
        &mut self,
        text: &str,
        was: Option<Open>,
        selected: (usize, usize),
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
            open.show(spot.tex(), selected);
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
        piece.levels.is_empty()
            && (is_all || formula.signs().is_none() && piece.place == Place::Only)
    };
    let formula = formula.filter(is_whole);
    formula.map_or_else(|| text.to_owned(), |formula| formula.tex().to_owned())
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

/// `tex` in one line, without its comments.
pub(super) fn as_one_line(tex: &str) -> String {
    let tex = without_comments(tex);
    if !tex.contains('\n') {
        return tex;
    }
    let lines = tex.lines().filter(|line| !line.trim().is_empty());
    lines.collect::<Vec<_>>().join(" ")
}

/// `tex` without its comments. In an address and in `\verb`, a `%` begins none.
fn without_comments(tex: &str) -> String {
    let mut out = String::with_capacity(tex.len());
    let mut rest = tex;
    // How long `out` was behind the last name of a command.
    let mut name_end = None;
    while let Some(at) = rest.find(['%', '\\']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with('%') {
            // Its line break and the blanks behind that belong to it.
            let end = rest.find('\n').unwrap_or(rest.len());
            rest = rest[end..].trim_start();
            if name_end == Some(out.len()) && rest.starts_with(is_in_name) {
                out.push(' ');
            }
            continue;
        }
        let name = rest[1..].trim_start_matches(is_in_name);
        let name = &rest[1..rest.len() - name.len()];
        let end = 1 + name.len();
        let end = end
            + match name {
                "" => rest[1..].chars().next().map_or(0, char::len_utf8),
                "href" | "url" | "nolinkurl" | "path" => length_of_group(&rest[end..]),
                "includegraphics" => {
                    let options = length_of_options(&rest[end..]);
                    options + length_of_group(&rest[end + options..])
                }
                "verb" => length_of_verb(&rest[end..]),
                _ => 0,
            };
        if rest.starts_with("\\\n") {
            // The same as with a space, and it is one line.
            out.push_str(r"\ ");
        } else {
            out.push_str(&rest[..end]);
        }
        if !name.is_empty() && end == 1 + name.len() {
            name_end = Some(out.len());
        }
        rest = &rest[end..];
    }
    out + rest
}

/// Whether the name of a command can have `sign`. The engine takes an `@` for a letter there.
fn is_in_name(sign: char) -> bool {
    sign.is_ascii_alphabetic() || sign == '@'
}

/// How long the options in brackets are that `rest` begins with, with the blanks before them. They are in one line.
fn length_of_options(rest: &str) -> usize {
    let start = rest.len() - rest.trim_start().len();
    let options = &rest[start..];
    let end = options.find([']', '%', '\\', '\n']);
    let end = end.filter(|end| options.starts_with('[') && options[*end..].starts_with(']'));
    end.map_or(0, |end| start + end + 1)
}

/// How long the group in braces is that `rest` begins with, with the blanks before it. One without an end takes all of
/// `rest`.
fn length_of_group(rest: &str) -> usize {
    let start = rest.len() - rest.trim_start().len();
    if !rest[start..].starts_with('{') {
        return 0;
    }
    let (mut depth, mut is_escaped) = (0, false);
    for (at, sign) in rest[start..].char_indices() {
        match sign {
            _ if is_escaped => {}
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        is_escaped = sign == '\\' && !is_escaped;
        if depth == 0 {
            return start + at + 1;
        }
    }
    rest.len()
}

/// How long the rest of a `\verb` is, up to the second of its signs. One without an end takes all of `rest`.
fn length_of_verb(rest: &str) -> usize {
    let start = usize::from(rest.starts_with('*'));
    let mut signs = rest[start..].chars();
    let Some(sign) = signs.next() else {
        return start;
    };
    let inner = signs.as_str();
    let end = inner.find(sign).map(|at| at + sign.len_utf8());
    rest.len() - inner.len() + end.unwrap_or(inner.len())
}
