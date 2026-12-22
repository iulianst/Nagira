//! The shown document as the editor holds it: its text, what the file holds as last saved, and the
//! file's BOM and line-ending style, so a save writes the bytes back exactly.

use nagira_core::ByteRange;
use nagira_core::newline::{self, LineEnding};
use rune::TextEdit;
use rune::edit::LastEdit;

/// What a save writes, and what it expects the file to hold.
#[derive(Debug)]
pub struct Write {
    /// The text to write, without the BOM.
    pub text: String,
    /// Whether to write a BOM before it.
    pub has_bom: bool,
    /// The text the file held when it was last loaded or saved.
    pub expected: String,
    /// Which of the document's saves this is. Only the latest one's end counts.
    pub number: u64,
}

/// An open document. The editor's text is `edit.text`; `saved` is the text the file holds as last
/// loaded or saved. The two differ while there are unsaved edits.
#[derive(Clone, Debug)]
pub struct Document {
    /// The editor's text and caret, without the BOM. Edits change it, and the rendered view and the
    /// save read it.
    pub edit: TextEdit,
    /// The text the file holds, without the BOM, as last loaded or saved.
    saved: String,
    /// Whether the file starts with a UTF-8 BOM, which a save writes back.
    has_bom: bool,
    /// Whether the file was seen to differ from `saved` while there were edits. Until a save or a
    /// reload, the document counts as unsaved even with every edit undone.
    stale: bool,
    /// The text of the save asked for last, until it ends.
    saving: Option<String>,
    /// How many saves have been asked for.
    saves: u64,
    /// The style of the file's line breaks: a new break takes it.
    ending: LineEnding,
}

impl Document {
    /// A document holding `text`, as the file holds it, with or without its BOM.
    pub fn from_text(text: &str, has_bom: bool) -> Self {
        let mut edit = TextEdit::new(text);
        edit.set_caret(0);
        Self {
            edit,
            saved: text.to_owned(),
            has_bom,
            stale: false,
            saving: None,
            saves: 0,
            ending: newline::dominant(text),
        }
    }

    /// Puts the caret where `earlier` had it, or as near as this text allows. A reload of the same
    /// file keeps the reader's place.
    pub fn keep_caret(&mut self, earlier: &Document) {
        let (_, mut caret) = earlier.edit.range();
        caret = caret.min(self.edit.text.len());
        let text = &self.edit.text;
        while !text.is_char_boundary(caret)
            || (text[..caret].ends_with('\r') && text[caret..].starts_with('\n'))
        {
            caret -= 1;
        }
        self.edit.set_caret(caret);
    }

    /// Whether any of the document's line breaks is CRLF.
    pub fn has_crlf(&self) -> bool {
        self.edit.text.contains("\r\n")
    }

    /// The editor's text, without the BOM.
    pub fn text(&self) -> &str {
        &self.edit.text
    }

    /// Whether the text has edits the file does not hold, or is about to lose to a save under way:
    /// one that writes other text than this.
    pub fn is_dirty(&self) -> bool {
        self.stale
            || self.edit.text != self.saved
            || self
                .saving
                .as_ref()
                .is_some_and(|text| *text != self.edit.text)
    }

    /// Records that the file on disk no longer holds what this document last saw.
    pub fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// Records that the file holds what this document last saw after all. Returns whether it had
    /// been marked stale.
    pub fn clear_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    /// Whether the file holding `text` (with or without a BOM) is the one this document last saw,
    /// or the one it is writing now.
    pub fn holds(&self, text: &str, has_bom: bool) -> bool {
        self.has_bom == has_bom && (self.saved == text || self.saving.as_deref() == Some(text))
    }

    /// Whether a save is under way.
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Whether the saves asked for end with the file holding the text as it is now. `queued` is the
    /// text a save that follows the one under way was asked for with.
    pub fn will_write_all(&self, queued: Option<&str>) -> bool {
        let last = queued.or(self.saving.as_deref());
        !self.stale && self.saving.is_some() && last == Some(self.edit.text.as_str())
    }

    /// Whether the save numbered `number` is the one under way.
    pub fn is_latest_save(&self, number: u64) -> bool {
        self.saving.is_some() && self.saves == number
    }

    /// What to write now. The document is saving until [`Document::saved`] or
    /// [`Document::not_saved`].
    pub fn start_save(&mut self) -> Write {
        self.saving = Some(self.edit.text.clone());
        self.saves += 1;
        Write {
            number: self.saves,
            text: self.edit.text.clone(),
            has_bom: self.has_bom,
            expected: self.saved.clone(),
        }
    }

    /// Records that the file now holds `text`.
    pub fn saved(&mut self, text: String) {
        self.saving = None;
        self.saved = text;
        self.stale = false;
    }

    /// Records that the save ended without writing.
    pub fn not_saved(&mut self) {
        self.saving = None;
    }

    /// Writes the line breaks of the text just inserted in the document's style, within the same
    /// undo step. Only that text changes.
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
        let after_len = self.edit.text.len();
        self.edit.undo();
        let (at, removed) = (last.at as usize, last.removed as usize);
        // A step that holds more than this edit does not tell what was replaced.
        let one_edit = self.edit.text.len() + last.inserted as usize == after_len + removed;
        let replaced = one_edit
            .then(|| self.edit.text.get(at..at + removed))
            .flatten()
            .unwrap_or_default()
            .to_owned();
        self.edit.redo();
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
    /// selected and without its `\r`s. Text moved or copied within the document gets its own
    /// bytes back, even in a file of mixed endings; text from elsewhere takes the document's
    /// style. The drop stays one undo step.
    pub fn repair_drop(&mut self) {
        let (start, end) = self.edit.range();
        if start == end {
            return;
        }
        let dropped = self.edit.text[start..end].to_owned();
        let after_len = self.edit.text.len();
        // Undoing shows the text before the drop, with the dragged text selected.
        self.edit.undo();
        let before = self.edit.text.clone();
        let source = self.edit.range();
        let original = self.edit.text[source.0..source.1].to_owned();
        let within = original.replace("\r\n", "\n") == dropped;
        let moved = within && self.edit.text.len() == after_len + original.len() - dropped.len();
        let restored = if within {
            original
        } else {
            newline::normalize(&dropped, self.ending)
        };
        // The text around the drop can still join one of its line breaks.
        let mut whole = before.clone();
        if moved {
            whole.replace_range(source.0..source.1, "");
        }
        whole.insert_str(start, &restored);
        let inserted = ByteRange::new(start as u32, (start + restored.len()) as u32);
        let restored = newline::restyle(&whole, inserted, &restored, self.ending);
        if restored == dropped {
            self.edit.redo();
        } else {
            self.edit.undo_group(|edit| {
                if moved {
                    edit.set_selection(source.0, source.1);
                    edit.insert("");
                }
                edit.set_caret(start);
                edit.insert(&restored);
            });
            // The text was moved to where it was. Redo would still bring back Rune's own drop.
            if self.edit.text == before {
                self.edit.redo();
                self.edit.amend_text(before);
            }
        }
        self.edit.set_selection(start, start + restored.len());
    }

    /// Inserts a line break at the caret, in the document's line-ending style, replacing the
    /// selection.
    pub fn insert_line_break(&mut self) {
        self.insert_text("\n");
    }

    /// Inserts pasted text at the caret, replacing the selection, with its line breaks in the
    /// document's style.
    pub fn insert_text(&mut self, text: &str) {
        // Right from the start, so that undo and redo know the caret's place after a line break.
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
mod tests {
    use super::*;
    use nagira_core::Source;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nagira-doc-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch folder");
        let path = dir.join("doc.md");
        fs::write(&path, bytes).expect("write");
        path
    }

    fn with_caret(text: &str, caret: usize) -> Document {
        let mut doc = Document::from_text(text, false);
        doc.edit.set_caret(caret);
        doc
    }

    #[test]
    fn a_line_break_in_a_crlf_document_is_crlf() {
        let mut doc = with_caret("a\r\nb", 1);
        doc.insert_line_break();
        assert_eq!(doc.text(), "a\r\n\r\nb");
    }

    #[test]
    fn a_line_break_in_an_lf_document_is_lf() {
        let mut doc = with_caret("a\nb", 1);
        doc.insert_line_break();
        assert_eq!(doc.text(), "a\n\nb");
    }

    #[test]
    fn pasted_line_breaks_take_the_document_style_and_the_rest_is_kept() {
        let mut doc = with_caret("a\r\nb", 1);
        doc.insert_text("x\ny\r\nz");
        assert_eq!(doc.text(), "ax\r\ny\r\nz\r\nb");
    }

    /// Moves or copies `from..to` to `dst` as Rune's drag does, then repairs it.
    fn dragged(text: &str, (from, to): (usize, usize), dst: usize, copy: bool) -> Document {
        let mut doc = Document::from_text(text, false);
        doc.edit.set_selection(from, to);
        assert!(doc.edit.drag_selection_to(dst, copy));
        doc.repair_drop();
        doc
    }

    #[test]
    fn moved_lines_keep_their_own_endings_and_undo_in_one_step() {
        let text = "a\r\nb\nc\r\n";
        let mut doc = dragged(text, (0, 5), text.len(), false);
        assert_eq!(doc.text(), "c\r\na\r\nb\n");
        doc.edit.undo();
        assert_eq!(doc.text(), text);
        doc.edit.redo();
        assert_eq!(doc.text(), "c\r\na\r\nb\n");
    }

    #[test]
    fn lines_moved_up_and_copied_lines_keep_their_endings() {
        assert_eq!(dragged("a\r\nb\r\n", (3, 6), 0, false).text(), "b\r\na\r\n");
        assert_eq!(
            dragged("a\r\nb\r\n", (0, 3), 6, true).text(),
            "a\r\nb\r\na\r\n"
        );
    }

    #[test]
    fn a_kept_caret_does_not_land_inside_a_crlf() {
        let earlier = with_caret("abc\r\ndef", 3);
        let mut reloaded = Document::from_text("ab\r\ndef", false);
        reloaded.keep_caret(&earlier);
        assert_eq!(reloaded.edit.range(), (2, 2));
    }

    #[test]
    fn a_paste_replaces_the_selection() {
        let mut doc = Document::from_text("hello world", false);
        doc.edit.set_selection(6, 11);
        doc.insert_text("there");
        assert_eq!(doc.text(), "hello there");
    }

    #[test]
    fn undo_gives_back_the_original_bytes() {
        let mut doc = with_caret("a\r\nb\r\n", 1);
        doc.insert_line_break();
        doc.insert_text("x\ny");
        doc.edit.undo();
        doc.edit.undo();
        assert_eq!(doc.text(), "a\r\nb\r\n");
        assert!(!doc.is_dirty());
    }

    /// Saves as the worker does.
    fn save_to(doc: &mut Document, path: &Path) {
        let write = doc.start_save();
        nagira_core::save::write(path, write.has_bom, &write.text, crate::FILES).expect("saves");
        doc.saved(write.text);
    }

    #[test]
    fn a_document_is_dirty_until_its_text_is_saved() {
        let path = scratch("dirty", b"a");
        let mut doc = Document::from_text("a", false);
        doc.edit.set_caret(1);
        doc.insert_text("b");
        assert!(doc.is_dirty());
        save_to(&mut doc, &path);
        assert!(!doc.is_dirty());
    }

    #[test]
    fn an_unedited_document_saves_to_the_same_bytes() {
        let bytes = [
            &[0xEF, 0xBB, 0xBF][..],
            b"# T\r\n\nmixed\nno final newline  ",
        ]
        .concat();
        let path = scratch("identical", &bytes);
        let source = Source::load(&path).expect("loads");
        let mut doc = Document::from_text(source.text(), source.has_bom());
        save_to(&mut doc, &path);
        assert_eq!(fs::read(&path).expect("reads"), bytes);
    }

    #[test]
    fn edits_undone_before_a_save_save_the_original_bytes() {
        let bytes = b"one\r\ntwo\n";
        let path = scratch("undone", bytes);
        let source = Source::load(&path).expect("loads");
        let mut doc = Document::from_text(source.text(), source.has_bom());
        doc.edit.set_caret(3);
        doc.insert_line_break();
        doc.insert_text("again");
        doc.edit.undo();
        doc.edit.undo();
        save_to(&mut doc, &path);
        assert_eq!(fs::read(&path).expect("reads"), bytes);
    }
}

#[cfg(test)]
mod properties {
    use super::*;
    use proptest::prelude::*;

    /// One edit the editor makes, at a selection given as fractions of the text.
    #[derive(Clone, Debug)]
    enum Edit {
        LineBreak,
        Paste(String),
        Drag {
            to: f64,
            copy: bool,
        },
        /// Text an assistive tool puts in, which reaches the field without the `\r` of a CRLF.
        Assist(String),
        Save,
    }

    fn edit() -> impl Strategy<Value = Edit> {
        prop_oneof![
            Just(Edit::LineBreak),
            "[a-c\n]{0,6}".prop_map(Edit::Paste),
            (0.0..=1.0, any::<bool>()).prop_map(|(to, copy)| Edit::Drag { to, copy }),
            "[a-c\n]{0,6}".prop_map(Edit::Assist),
            Just(Edit::Save),
        ]
    }

    fn text() -> impl Strategy<Value = String> {
        let piece = prop::sample::select(vec!["a", "é", " ", "\n", "\r\n", "\r"]);
        prop::collection::vec(piece, 0..20).prop_map(|pieces| pieces.concat())
    }

    /// The byte offset `at` of the way through `text`, on a character, never inside a CRLF.
    fn offset(text: &str, at: f64) -> usize {
        let mut offset = (text.len() as f64 * at) as usize;
        while !text.is_char_boundary(offset)
            || (text[..offset].ends_with('\r') && text[offset..].starts_with('\n'))
        {
            offset -= 1;
        }
        offset
    }

    /// `at`, or the place before it when `at` is inside a CRLF.
    fn offset_at(text: &str, at: usize) -> usize {
        let inside = text[..at].ends_with('\r') && text[at..].starts_with('\n');
        at - usize::from(inside)
    }

    /// How many line breaks `text` has.
    fn breaks(text: &str) -> usize {
        newline::normalize(text, LineEnding::Lf)
            .matches('\n')
            .count()
    }

    proptest! {
        #[test]
        fn edits_touch_only_their_range_and_undo_to_the_original(
            original in text(),
            steps in prop::collection::vec((0.0..=1.0, 0.0..=1.0, edit()), 1..6),
        ) {
            let mut doc = Document::from_text(&original, false);
            let mut history = vec![original.clone()];
            // Whether text between a `\r` and a `\n` was taken out, which leaves the caret between them.
            let mut joined = false;
            for (from, to, edit) in steps {
                let before = doc.text().to_owned();
                let (a, b) = (offset(&before, from), offset(&before, to));
                let (start, end) = (a.min(b), a.max(b));
                doc.edit.break_history_group();
                doc.edit.set_selection(start, end);
                match edit {
                    Edit::Save => {
                        let write = doc.start_save();
                        prop_assert_eq!(&write.text, &before);
                        doc.saved(write.text);
                        prop_assert_eq!(doc.text(), before);
                        continue;
                    }
                    Edit::Assist(text) => {
                        let revision = doc.edit.content_revision();
                        doc.edit.insert(&text);
                        if doc.edit.content_revision() != revision {
                            doc.restyle_replaced();
                        }
                    }
                    Edit::LineBreak => doc.insert_line_break(),
                    Edit::Paste(pasted) => doc.insert_text(&pasted),
                    Edit::Drag { to, copy } => {
                        let dst = offset(&before, to);
                        doc.edit.drag_selection_to(dst, copy);
                        // Rune reports no change for a drag that leaves the text as it was.
                        if doc.text() != before {
                            doc.repair_drop();
                            // A drag moves bytes and never changes them, unless two line breaks
                            // would become one.
                            let mut expected = before.clone();
                            let moved = before[start..end].to_owned();
                            if copy {
                                expected.insert_str(dst, &moved);
                            } else if dst < start {
                                expected.replace_range(start..end, "");
                                expected.insert_str(dst, &moved);
                            } else {
                                expected.insert_str(dst, &moved);
                                expected.replace_range(start..end, "");
                            }
                            let added = if copy { breaks(&moved) } else { 0 };
                            joined |= breaks(doc.text()) < breaks(&before) + added;
                            if breaks(&expected) == breaks(&before) + added {
                                prop_assert_eq!(doc.text(), expected);
                            }
                            history.push(doc.text().to_owned());
                        }
                        continue;
                    }
                }
                let after = doc.text();
                prop_assert!(after.starts_with(&before[..start]));
                prop_assert!(after.ends_with(&before[end..]));
                joined |= breaks(after) < breaks(&before[..start]) + breaks(&before[end..]);
                if after != before {
                    history.push(after.to_owned());
                }
            }
            let edited = doc.text().to_owned();
            for _ in 0..history.len() * 2 {
                doc.edit.undo();
            }
            prop_assert_eq!(doc.text(), original);
            for _ in 0..history.len() * 2 {
                doc.edit.redo();
                let (caret, _) = doc.edit.range();
                prop_assert!(joined || caret == offset_at(doc.text(), caret), "inside a CRLF");
            }
            prop_assert_eq!(doc.text(), edited);
        }
    }
}
