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

#[test]
fn a_replacement_is_written_as_it_is() {
    let mut doc = Document::from_text("a\r\nb\nc\rd", false);
    let made = Replacement {
        range: ByteRange::new(3, 4),
        text: "x\ny\r\nz\rw".to_owned(),
    };
    assert_eq!(doc.replace(made.clone()), Some(made));
    assert_eq!(doc.text(), "a\r\nx\ny\r\nz\rw\nc\rd");
    let outside = Replacement {
        range: ByteRange::new(3, 99),
        text: String::new(),
    };
    assert_eq!(doc.replace(outside), None);
}

#[test]
fn a_replacement_joins_no_line_breaks() {
    let mut doc = Document::from_text("a\rx\nb", false);
    let made = Replacement {
        range: ByteRange::new(2, 3),
        text: String::new(),
    };
    let made = doc.replace(made).expect("it fits");
    assert_eq!(made.apply("a\rx\nb").as_deref(), Some(doc.text()));
    assert!(!doc.text().contains("\r\n") || doc.text().matches(['\r', '\n']).count() > 2);
}

#[test]
fn a_replacement_marks_the_document_unsaved() {
    let mut doc = Document::from_text("ab", true);
    assert!(!doc.is_dirty());
    let made = Replacement {
        range: ByteRange::new(1, 1),
        text: "x".to_owned(),
    };
    doc.replace(made);
    assert!(doc.is_dirty());
    assert_eq!(doc.start_save().text, "axb");
}

#[test]
fn a_replacement_is_one_undo_step_in_source_edit() {
    let mut doc = Document::from_text("one\r\ntwo", false);
    for (start, end, text) in [(3, 5, "\r\n\r\n"), (0, 1, "O")] {
        let range = ByteRange::new(start, end);
        doc.replace(Replacement {
            range,
            text: text.to_owned(),
        });
    }
    assert_eq!(doc.text(), "One\r\n\r\ntwo");
    doc.edit.undo();
    assert_eq!(doc.text(), "one\r\n\r\ntwo");
    doc.edit.undo();
    assert_eq!(doc.text(), "one\r\ntwo");
}
