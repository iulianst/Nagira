//! The shown document as the editor holds it: its text, what the file holds as last saved, and the
//! file's BOM and line-ending style, so a save writes the bytes back exactly.

use std::collections::VecDeque;
use std::sync::Arc;

use nagira_core::history::{Change, StepKind};
use nagira_core::newline::{self, LineEnding};
use nagira_core::{ByteRange, Replacement, is_same_file};
use rune::TextEdit;
use rune::edit::LastEdit;
use undo::Past;

pub(crate) mod undo;

/// What a save writes, and what it expects the file to hold.
#[derive(Debug)]
pub struct Write {
    /// The text to write, without the BOM.
    pub text: String,
    /// Whether to write a BOM before it.
    pub has_bom: bool,
    /// What it may write over: the texts of the document's own, and the version that the user chose to write over.
    pub expected: Vec<Arc<Seen>>,
    /// The number of its job.
    pub number: u64,
}

/// What a file was seen to have.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Seen {
    /// A text, without its BOM.
    Text { text: String, has_bom: bool },
    /// Bytes that are no text. `None` if not even these could be read.
    Other(Option<Vec<u8>>),
}

/// The version of the file that the user was asked about last. The file can have changed once more since, also back.
#[derive(Clone, Debug)]
struct Told {
    version: Arc<Seen>,
    /// The number of the newest save that was under way then, or 0.
    newest_save: u64,
}

/// A save that has not ended.
#[derive(Clone, Debug)]
struct Saving {
    number: u64,
    text: String,
}

/// An open document. The editor's text is `edit.text`; `saved` is the text the file holds as last
/// loaded or saved. The two differ while there are unsaved edits.
#[derive(Clone, Debug)]
pub struct Document {
    /// The editor's text and caret, without the BOM. Edits change it, and the rendered view and the
    /// save read it.
    pub edit: TextEdit,
    /// The text of its own that the file was last known to have, without the BOM: read there, or written by a save.
    saved: String,
    /// Whether the file starts with a UTF-8 BOM, which a save writes back.
    has_bom: bool,
    /// What the file was last found to have in place of a text of the document's own, while there were edits. The
    /// document counts as unsaved then even with every edit undone.
    other: Option<Arc<Seen>>,
    /// The bytes that a look found, if they are no text and another look has to tell whether they stay: a program can be
    /// in the middle of writing them. The document counts as unsaved meanwhile.
    unsettled: Option<Vec<u8>>,
    /// Kept until a save that started later has written, also while the file has a text of the document's own again.
    told: Option<Told>,
    /// The saves under way, oldest first.
    saves: VecDeque<Saving>,
    /// The style of the file's line breaks: a new break takes it.
    ending: LineEnding,
    /// The steps that led to the text.
    past: Past,
}

impl Document {
    /// A document holding `text`, as the file holds it, with or without its BOM.
    pub fn from_text(text: &str, has_bom: bool) -> Self {
        let mut edit = TextEdit::new(text);
        edit.set_caret(0);
        Self {
            past: Past::new(text, edit.content_revision()),
            edit,
            saved: text.to_owned(),
            has_bom,
            other: None,
            unsettled: None,
            told: None,
            saves: VecDeque::new(),
            ending: newline::dominant(text),
        }
    }

    /// Puts the caret where `earlier` had it, or as near as this text allows, and keeps the keyboard. A
    /// reload of the same file keeps the reader's place.
    pub fn keep_caret(&mut self, earlier: &Document) {
        let (_, mut caret) = earlier.edit.range();
        caret = caret.min(self.edit.text.len());
        let text = &self.edit.text;
        while !text.is_char_boundary(caret)
            || (text[..caret].ends_with('\r') && text[caret..].starts_with('\n'))
        {
            caret -= 1;
        }
        self.set_caret(caret);
        self.edit.focused = earlier.edit.focused;
    }

    /// Whether any of the document's line breaks is CRLF.
    pub fn has_crlf(&self) -> bool {
        self.edit.text.contains("\r\n")
    }

    /// The editor's text, without the BOM.
    pub fn text(&self) -> &str {
        &self.edit.text
    }

    /// Whether there are edits that the file does not hold for certain. While a save is under way that goes for any
    /// text: the file has none of them until the save has written.
    pub fn is_dirty(&self) -> bool {
        self.has_other() || self.edit.text != self.saved || self.is_saving()
    }

    /// Records that the file has `seen`, which is no text of the document's own.
    pub fn found(&mut self, seen: Arc<Seen>) {
        self.other = Some(seen);
        self.unsettled = None;
    }

    /// The bytes that a look found and that another look has to tell of.
    pub fn unsettled(&self) -> Option<&Vec<u8>> {
        self.unsettled.as_ref()
    }

    /// Notes such bytes, or that the file was found to have a text.
    pub fn set_unsettled(&mut self, bytes: Option<Vec<u8>>) {
        self.unsettled = bytes;
    }

    /// Whether the file was last found to have something that is no text, so that only the document has the text. A file
    /// that could not be read can still have one.
    pub fn has_only_copy(&self) -> bool {
        self.unsettled.is_some() || matches!(self.other.as_deref(), Some(Seen::Other(Some(_))))
    }

    /// Whether the file was last found to have something else than a text of the document's own.
    fn has_other(&self) -> bool {
        self.other.is_some() || self.unsettled.is_some()
    }

    /// What the file was last found to have, if that is no text of the document's own.
    pub fn other(&self) -> Option<&Arc<Seen>> {
        self.other.as_ref()
    }

    /// Records that the user is asked about `version` of the file.
    pub fn tell(&mut self, version: Arc<Seen>) {
        let newest_save = self.saves.back().map_or(0, |save| save.number);
        self.told = Some(Told {
            version,
            newest_save,
        });
    }

    /// The version of the file that the user was asked about last.
    pub fn told_version(&self) -> Option<&Arc<Seen>> {
        self.told.as_ref().map(|told| &told.version)
    }

    /// The texts of the document's own: the one that the file was last known to have, and those of the saves under way.
    fn own_texts(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.saved).chain(self.saves.iter().map(|save| &save.text))
    }

    /// The text of its own that a file with `text` has, with or without a BOM.
    fn own_text(&self, text: &str, has_bom: bool) -> Option<&String> {
        self.own_texts()
            .find(|own| is_same_file((own, self.has_bom), (text, has_bom)))
    }

    /// Whether a file with `text`, with or without a BOM, has a text of the document's own.
    pub fn holds(&self, text: &str, has_bom: bool) -> bool {
        self.own_text(text, has_bom).is_some()
    }

    /// Records that the file has `text`, with or without a BOM, if that is a text of the document's own.
    pub fn found_own(&mut self, text: &str, has_bom: bool) {
        if let Some(own) = self.own_text(text, has_bom).cloned() {
            self.saved = own;
            self.other = None;
        }
    }

    /// Whether a save is under way.
    pub fn is_saving(&self) -> bool {
        !self.saves.is_empty()
    }

    /// Whether the saves asked for end with the file holding the text as it is now. `queued` is the
    /// text a save that follows the one under way was asked for with.
    pub fn will_write_all(&self, queued: Option<&str>) -> bool {
        let last = self.saves.back().map(|save| save.text.as_str());
        let is_all = queued.or(last) == Some(self.edit.text.as_str());
        !self.has_other() && self.is_saving() && is_all
    }

    /// Whether the save numbered `number` is under way.
    pub fn has_save(&self, number: u64) -> bool {
        self.saves.iter().any(|save| save.number == number)
    }

    /// What to write now, with the job `number`. With `overwrite` it also goes over the version that the user was asked
    /// about. The save is under way until [`Document::saved`] or [`Document::not_saved`].
    pub fn start_save(&mut self, number: u64, overwrite: bool) -> Write {
        self.end_run();
        let has_bom = self.has_bom;
        let own = self.own_texts().cloned();
        let own = own.map(|text| Arc::new(Seen::Text { text, has_bom }));
        let told = self.told_version().filter(|_| overwrite).cloned();
        let expected = own.chain(told).collect();
        self.saves.push_back(Saving {
            number,
            text: self.edit.text.clone(),
        });
        Write {
            number,
            text: self.edit.text.clone(),
            has_bom: self.has_bom,
            expected,
        }
    }

    /// Records that the save `number` has written its text.
    pub fn saved(&mut self, number: u64) {
        if let Some(save) = self.end_save(number) {
            self.saved = save.text;
            self.other = None;
            self.unsettled = None;
            self.told.take_if(|told| told.newest_save < number);
        }
    }

    /// Records that the save `number` ended without writing.
    pub fn not_saved(&mut self, number: u64) {
        self.end_save(number);
    }

    fn end_save(&mut self, number: u64) -> Option<Saving> {
        let at = self.saves.iter().position(|save| save.number == number)?;
        self.saves.remove(at)
    }

    /// Writes the line breaks of the text just inserted in the document's style. Only that text
    /// changes.
    pub fn restyle_inserted(&mut self) {
        if let Some(last) = self.latest_edit() {
            self.restyle(inserted_range(last), "");
        }
    }

    /// As [`Document::restyle_inserted`], for text that took the place of other text: a line that was
    /// there before keeps its own ending. Rune drops the `\r` of every CRLF in the new text.
    pub fn restyle_replaced(&mut self) {
        let Some(last) = self.latest_edit() else {
            return;
        };
        let (at, removed) = (last.at as usize, last.removed as usize);
        let earlier = self.earlier();
        // Text that more than this edit changed does not tell what was replaced.
        let one_edit = earlier.len() + last.inserted as usize == self.edit.text.len() + removed;
        let replaced = one_edit
            .then(|| earlier.get(at..at + removed))
            .flatten()
            .unwrap_or_default()
            .to_owned();
        self.restyle(inserted_range(last), &replaced);
    }

    /// The edit that made the text what it is, if it was in one place and is not a composition.
    fn latest_edit(&self) -> Option<LastEdit> {
        self.edit.last_edit().filter(|last| {
            !self.edit.is_composing() && last.new_rev == self.edit.content_revision()
        })
    }

    /// Puts the line breaks in `inserted` right, as [`newline::restyle`] says.
    fn restyle(&mut self, inserted: ByteRange, replaced: &str) {
        let (start, end) = (inserted.start as usize, inserted.end as usize);
        let text = &self.edit.text;
        let restyled = newline::restyle(text, inserted, replaced, self.ending);
        if restyled == text[start..end] {
            return;
        }
        let whole = [&text[..start], &restyled, &text[end..]].concat();
        let caret_follows = self.edit.range() == (end, end);
        self.edit.amend_text(whole);
        let end = start + restyled.len();
        // Rune can leave the caret between the `\r` and the `\n`.
        if caret_follows {
            self.edit.set_caret(end);
        }
    }

    /// Puts right the line breaks of a drop Rune has just made, which leaves the dropped text
    /// selected and without its `\r`s, and records it. Text moved or copied within the document gets
    /// its own bytes back, even in a file of mixed endings; text from elsewhere takes the document's
    /// style.
    pub fn repair_drop(&mut self) {
        let (start, end) = self.edit.range();
        if start == end {
            self.record(StepKind::Other);
            return;
        }
        let dropped = self.edit.text[start..end].to_owned();
        let after_len = self.edit.text.len();
        // Undoing shows the text before the drop, with the dragged text selected.
        self.edit.undo();
        let source = self.edit.range();
        let before = (self.edit.anchor, self.edit.focus);
        let original = self.edit.text[source.0..source.1].to_owned();
        let within = original.replace("\r\n", "\n") == dropped;
        let moved = within && self.edit.text.len() == after_len + original.len() - dropped.len();
        let restored = if within {
            original.clone()
        } else {
            newline::normalize(&dropped, self.ending)
        };
        // The text around the drop can still join one of its line breaks.
        let mut whole = self.edit.text.clone();
        let mut changes = Vec::new();
        if moved {
            whole.replace_range(source.0..source.1, "");
            changes.push(Change {
                at: source.0,
                old: original,
                new: String::new(),
            });
        }
        whole.insert_str(start, &restored);
        let inserted = ByteRange::new(start as u32, (start + restored.len()) as u32);
        let new = newline::restyle(&whole, inserted, &restored, self.ending);
        whole.replace_range(start..start + restored.len(), &new);
        self.edit.amend_text(whole);
        self.edit.set_selection(start, start + new.len());
        changes.push(Change {
            at: start,
            old: String::new(),
            new,
        });
        let kind = if moved {
            StepKind::Move
        } else {
            StepKind::Paste
        };
        self.record_changes(kind, changes, before);
    }

    /// Makes one replacement, kept [apart](Replacement::apart). Returns it as it was made. Nothing else is
    /// changed in the text. The caller records it.
    pub fn replace(&mut self, replacement: Replacement) -> Option<Replacement> {
        self.replace_at(replacement, 0).map(|(made, _)| made)
    }

    /// As [`Document::replace`], with where `caret` is after it. It is a place in the text as
    /// `replacement` alone would leave it.
    pub fn replace_at(
        &mut self,
        replacement: Replacement,
        caret: u32,
    ) -> Option<(Replacement, u32)> {
        let (made, caret) = replacement.apart_at(&self.edit.text, caret);
        if !made.fits(&self.edit.text) {
            return None;
        }
        let ByteRange { start, end } = made.range;
        self.edit.set_selection(start as usize, end as usize);
        self.edit.insert(&made.text);
        Some((made, caret))
    }

    /// The style of the file's line breaks.
    pub fn ending(&self) -> LineEnding {
        self.ending
    }

    /// Inserts a line break at the caret, in the document's line-ending style, replacing the
    /// selection.
    pub fn insert_line_break(&mut self) {
        self.insert("\n");
        self.record(StepKind::LineBreak);
    }

    /// Inserts a line break after the caret, replacing the selection.
    pub fn open_line(&mut self) {
        let (start, _) = self.edit.range();
        self.insert("\n");
        self.edit.set_caret(start);
        self.record(StepKind::LineBreak);
    }

    /// Inserts pasted text at the caret, replacing the selection, with its line breaks in the
    /// document's style.
    pub fn paste(&mut self, text: &str) {
        self.insert(text);
        self.record(StepKind::Paste);
    }

    /// Types a tab at the caret, replacing the selection.
    pub fn insert_tab(&mut self) {
        self.edit.insert("\t");
        self.record(StepKind::Typing);
    }

    fn insert(&mut self, text: &str) {
        // Right from the start: Rune can leave the caret inside a line break put right later.
        let (start, end) = self.edit.range();
        let whole = [&self.edit.text[..start], text, &self.edit.text[end..]].concat();
        let inserted = ByteRange::new(start as u32, (start + text.len()) as u32);
        let restyled = newline::restyle(&whole, inserted, "", self.ending);
        self.edit.insert(&restyled);
    }
}

/// Where the text an edit put in is.
fn inserted_range(edit: LastEdit) -> ByteRange {
    ByteRange::new(edit.at, edit.at + edit.inserted)
}

#[cfg(test)]
mod tests;
