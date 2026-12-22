//! Unsaved edits to the shown document: saving them, the prompts asked before they are left behind,
//! and a file that changes on disk under them.

use std::path::Path;

use nagira_i18n::Message;
use rune::{Chord, KeyEvent, QuitResponse, Tx};

use crate::dialog::{Answer, Dialog, Next, Prompt};
use crate::document::Document;
use crate::{Loaded, State, run_next};

/// The key that saves the shown document.
const SAVE_CHORD: &str = "mod+s";

/// Whether `ev` is the save shortcut.
pub fn is_save_key(ev: &KeyEvent, tx: &Tx) -> bool {
    Chord::parse(SAVE_CHORD).is_ok_and(|chord| chord.matches_tx(ev, tx))
}

/// Saves the shown document's edits to its file, and reports whether they are saved. The file is
/// not written over when it changed on disk: the Changed prompt asks first.
pub fn save(s: &mut State) -> bool {
    let Some(path) = s.shown_path().map(Path::to_path_buf) else {
        return false;
    };
    let Some(doc) = s.doc.as_ref() else {
        return false;
    };
    if !doc.is_dirty() {
        return true;
    }
    if doc.changed_on_disk(&path) {
        s.dialog = Some(Dialog::Prompt(Prompt::Changed(None)));
        return false;
    }
    write(s, &path)
}

/// Writes the document to `path` as it is, whatever the file on disk holds. A failure is shown
/// and the edits are kept.
fn write(s: &mut State, path: &Path) -> bool {
    let Some(doc) = s.doc.as_mut() else {
        return false;
    };
    match doc.save_to(path) {
        Ok(()) => true,
        Err(err) => {
            s.report(Message::SaveFailed, &err);
            false
        }
    }
}

/// Replaces the shown document with the file's current text, dropping its unsaved edits, and
/// reports whether it did. A failure is shown and the edits are kept.
fn reload(s: &mut State) -> bool {
    let Some(path) = s.shown_path().map(Path::to_path_buf) else {
        return false;
    };
    match crate::load_file(&path) {
        Ok(loaded) => {
            s.reload_shown(loaded);
            true
        }
        Err(err) => {
            s.report(Message::OpenFailed, &err);
            false
        }
    }
}

/// Puts `prompt` back up after the save or reload it asked for failed: behind the failures'
/// dialogs, or on its own.
fn keep_prompt(s: &mut State, prompt: Prompt) {
    place_under(&mut s.dialog, Dialog::Prompt(prompt));
}

/// Whether doing `next` would leave the shown document's unsaved edits behind. Showing the file
/// that is shown already, or closing a file that is not, leaves them alone.
pub fn leaves_edits(s: &State, next: &Next) -> bool {
    if !s.doc.as_ref().is_some_and(Document::is_dirty) {
        return false;
    }
    let shown = s.shown_path();
    match next {
        Next::Show(path) | Next::Open(path) => shown != Some(path.as_path()),
        Next::Close(path) => shown == Some(path.as_path()),
        Next::Quit => true,
    }
}

/// Does `next` now, unless it would leave unsaved edits behind; then the Unsaved prompt asks first.
pub fn leave_or_run(s: &mut State, tx: &mut Tx, next: Next) {
    if leaves_edits(s, &next) {
        s.dialog = Some(Dialog::Prompt(Prompt::Unsaved(next)));
    } else {
        run_next(s, tx, next);
    }
}

/// Carries out the answer to the open prompt. The prompt closes, unless the answer leaves it open:
/// a save or reload that fails keeps the prompt up, and a save that finds the file changed opens
/// the Changed prompt, which remembers what was to happen next.
pub fn answer(s: &mut State, tx: &mut Tx, answer: Answer) {
    match s.dialog.take() {
        Some(Dialog::Prompt(Prompt::Unsaved(next))) => match answer {
            Answer::Save => {
                if save(s) {
                    run_next(s, tx, next);
                } else if let Some(Dialog::Prompt(Prompt::Changed(waiting))) = &mut s.dialog {
                    *waiting = Some(next);
                } else {
                    keep_prompt(s, Prompt::Unsaved(next));
                }
            }
            Answer::Discard => {
                // The edits stay until what replaces them has loaded, so a failed open keeps
                // them. Quitting loads nothing, and would ask again.
                if next == Next::Quit {
                    s.doc = None;
                }
                run_next(s, tx, next);
            }
            _ => {}
        },
        Some(Dialog::Prompt(Prompt::Changed(next))) => {
            let done = match answer {
                Answer::Overwrite => match s.shown_path().map(Path::to_path_buf) {
                    Some(path) => write(s, &path),
                    None => false,
                },
                Answer::Reload => reload(s),
                _ => return,
            };
            match next {
                Some(next) if done => run_next(s, tx, next),
                next if !done => keep_prompt(s, Prompt::Changed(next)),
                _ => {}
            }
        }
        other => s.dialog = other,
    }
}

/// Puts `dialog` below every failure stacked in `slot`, or in `slot` itself when there is none.
fn place_under(slot: &mut Option<Dialog>, dialog: Dialog) {
    match slot {
        Some(Dialog::Error(failure)) => {
            let mut then = failure.then.take().map(|then| *then);
            place_under(&mut then, dialog);
            failure.then = then.map(Box::new);
        }
        _ => *slot = Some(dialog),
    }
}

/// The leave that waits behind `dialog`.
fn waiting_leave(dialog: Option<Dialog>) -> Option<Next> {
    match dialog? {
        Dialog::Prompt(Prompt::Unsaved(next)) => Some(next),
        Dialog::Prompt(Prompt::Changed(next)) => next,
        Dialog::Error(failure) => waiting_leave(failure.then.map(|then| *then)),
        Dialog::Settings => None,
    }
}

/// Applies a file that was read again while it is shown. A file that holds what the document last
/// saw changes nothing, which includes the write of a save. Unsaved edits are kept, and the Changed
/// prompt asks what to do. Otherwise the document takes the file's text, with its scroll and caret
/// kept. Returns whether the view must be redrawn.
pub fn apply_disk(s: &mut State, loaded: Loaded) -> bool {
    match s.doc.as_mut() {
        Some(doc) if doc.holds(&loaded.text, loaded.has_bom) => doc.clear_stale(),
        Some(doc) if doc.is_dirty() => {
            doc.mark_stale();
            let next = waiting_leave(s.dialog.take());
            s.dialog = Some(Dialog::Prompt(Prompt::Changed(next)));
            true
        }
        _ => {
            s.reload_shown(loaded);
            true
        }
    }
}

/// Asks before the app quits while the shown document has unsaved edits. Quitting waits for the
/// answer, which quits the app or keeps it open.
pub fn quit_request(s: &mut State, _tx: &mut Tx) -> QuitResponse {
    let response = quit_response(s);
    if response == QuitResponse::Defer {
        s.dialog = Some(Dialog::Prompt(Prompt::Unsaved(Next::Quit)));
    }
    response
}

/// Whether the app may quit now: not while the shown document has unsaved edits.
fn quit_response(s: &State) -> QuitResponse {
    if s.doc.as_ref().is_some_and(Document::is_dirty) {
        QuitResponse::Defer
    } else {
        QuitResponse::Quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Listed;
    use nagira_core::open_files::OpenFile;
    use std::path::PathBuf;

    fn listed(path: &str) -> Listed {
        Listed {
            file: OpenFile {
                path: PathBuf::from(path),
                opened_at: 0,
            },
            missing: false,
        }
    }

    /// A state showing `a.md` with `dirty` edits, and listing `a.md` and `b.md`.
    fn showing_a(dirty: bool) -> State {
        let mut s = State {
            files: vec![listed("a.md"), listed("b.md")],
            active: Some(0),
            ..State::default()
        };
        let mut doc = Document::from_text("text", false);
        if dirty {
            doc.edit.set_caret(4);
            doc.insert_text("!");
        }
        s.doc = Some(doc);
        s
    }

    fn at(path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    #[test]
    fn leaving_the_shown_file_with_edits_asks_and_other_moves_do_not() {
        let s = showing_a(true);
        assert!(leaves_edits(&s, &Next::Show(at("b.md"))));
        assert!(leaves_edits(&s, &Next::Open(at("c.md"))));
        assert!(leaves_edits(&s, &Next::Close(at("a.md"))));
        assert!(leaves_edits(&s, &Next::Quit));
        assert!(
            !leaves_edits(&s, &Next::Show(at("a.md"))),
            "showing it again keeps the edits"
        );
        assert!(!leaves_edits(&s, &Next::Open(at("a.md"))));
        assert!(
            !leaves_edits(&s, &Next::Close(at("b.md"))),
            "closing another file keeps the edits"
        );
    }

    #[test]
    fn a_document_without_edits_is_left_without_asking() {
        let s = showing_a(false);
        assert!(!leaves_edits(&s, &Next::Show(at("b.md"))));
        assert!(!leaves_edits(&s, &Next::Quit));
    }

    #[test]
    fn quitting_waits_while_the_shown_document_has_unsaved_edits() {
        assert_eq!(quit_response(&showing_a(true)), QuitResponse::Defer);
        assert_eq!(quit_response(&showing_a(false)), QuitResponse::Quit);
        assert_eq!(quit_response(&State::default()), QuitResponse::Quit);
    }
}
