//! Unsaved edits to the shown document: saving them, the prompts asked before they are left behind,
//! and a file that changes on disk under them.

use std::path::{Path, PathBuf};

use nagira_i18n::Message;
use rune::{Chord, KeyEvent, QuitResponse, Tx};

use crate::dialog::{Answer, Dialog, Next, Prompt};
use crate::document::Document;
use crate::files::{
    Purpose, keep_edits, mark_old, quits_after_reload, request_load, stop_reload, supersede,
};
use crate::io::{Job, Saved};
use crate::{Loaded, State, run_next};

/// The key that saves the shown document.
const SAVE_CHORD: &str = "mod+s";

/// Whether `ev` is the save shortcut.
pub fn is_save_key(ev: &KeyEvent, tx: &Tx) -> bool {
    Chord::parse(SAVE_CHORD).is_ok_and(|chord| chord.matches_tx(ev, tx))
}

/// Saves the shown document's edits to its file. The file is not written over when it changed on
/// disk: the Changed prompt asks first. With a save under way, another follows it.
pub fn save(s: &mut State, tx: &mut Tx) {
    s.when_written(tx, save_written);
}

fn save_written(s: &mut State, tx: &mut Tx) {
    keep_edits(s);
    // A save ends a run of typing also when nothing is written for it now.
    if let Some(doc) = &mut s.doc {
        doc.end_run();
    }
    let Some(path) = s.shown_path().map(Path::to_path_buf) else {
        return;
    };
    let Some(doc) = s.doc.as_ref() else {
        return;
    };
    if doc.is_saving() {
        s.after_save.again = Some(doc.text().to_owned());
    } else if doc.is_dirty() {
        write(s, tx, path, false);
    } else {
        leave_after_save(s, tx);
    }
}

/// Asks for the document to be written to `path`.
fn write(s: &mut State, tx: &mut Tx, path: PathBuf, overwrite: bool) {
    let Some(doc) = s.doc.as_mut() else {
        return;
    };
    let write = doc.start_save();
    s.submit(
        tx,
        Job::Save {
            path,
            write,
            overwrite,
        },
    );
}

/// What was asked for while a save was under way, and happens when it ends.
#[derive(Clone, Debug, Default)]
pub(crate) struct AfterSave {
    /// The leave that waits for the edits to be written.
    leave: Option<Next>,
    /// The text when another save was asked for, which follows the one under way.
    again: Option<String>,
}

/// The end of a save, as the worker reports it.
#[derive(Debug)]
pub(crate) struct SaveEnd {
    pub(crate) path: PathBuf,
    /// The text it was to write.
    pub(crate) text: String,
    pub(crate) number: u64,
    pub(crate) overwrite: bool,
    pub(crate) outcome: Saved,
}

/// Takes the end of a save. A failure is shown and the edits are kept. The leave waiting for the
/// save goes ahead once everything is written.
pub(crate) fn saved(s: &mut State, tx: &mut Tx, end: SaveEnd) {
    let SaveEnd {
        path,
        text,
        number,
        overwrite,
        outcome,
    } = end;
    let shown = s.shown_path() == Some(path.as_path());
    let Some(doc) = s
        .doc
        .as_mut()
        .filter(|doc| shown && doc.is_latest_save(number))
    else {
        // The document was left while it was written, or a later save supersedes this one.
        if let Saved::Failed(err) = outcome {
            s.report(Message::SaveFailed, &err);
        }
        return;
    };
    match outcome {
        Saved::Written => {
            doc.saved(text);
            if s.after_save.again.take().is_some() {
                save(s, tx);
            } else {
                leave_after_save(s, tx);
            }
        }
        Saved::Changed => {
            doc.not_saved();
            let next = std::mem::take(&mut s.after_save)
                .leave
                .or_else(|| waiting_leave(s.dialog.clone()));
            raise(s, Prompt::Changed(next));
        }
        Saved::Failed(err) => {
            doc.not_saved();
            let next = std::mem::take(&mut s.after_save).leave;
            s.report(Message::SaveFailed, &err);
            if overwrite {
                raise(s, Prompt::Changed(next));
            } else if let Some(next) = next {
                raise(s, Prompt::Unsaved(next));
            }
        }
    }
}

/// Does the leave that waited for a save, asking again if there are new edits.
fn leave_after_save(s: &mut State, tx: &mut Tx) {
    if let Some(next) = s.after_save.leave.take() {
        leave_or_run(s, tx, next);
    }
}

/// Drops the leave that waits for a save, unless it is a quit.
pub(crate) fn drop_waiting_leave(s: &mut State) {
    let leave = s.after_save.leave.take();
    s.after_save.leave = leave.filter(|next| *next == Next::Quit);
}

/// Whether the saves asked for write every edit, so a leave only has to wait for them.
fn is_saving_all(s: &State) -> bool {
    let queued = s.after_save.again.as_deref();
    s.doc.as_ref().is_some_and(|doc| doc.will_write_all(queued))
}

/// Puts `prompt` up, below any failure being shown and in place of anything else.
pub(crate) fn raise(s: &mut State, prompt: Prompt) {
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
        Next::Show(path) | Next::Open(path) | Next::Follow(path, _) => {
            shown != Some(path.as_path())
        }
        Next::Close(path) => shown == Some(path.as_path()),
        Next::Quit => true,
    }
}

/// Does `next` now, unless it would leave unsaved edits behind. Edits being saved are waited for;
/// for others the Unsaved prompt asks first.
pub fn leave_or_run(s: &mut State, tx: &mut Tx, next: Next) {
    s.when_written(tx, |s, tx| leave_written(s, tx, next));
}

fn leave_written(s: &mut State, tx: &mut Tx, next: Next) {
    // A quit that is waiting stands: nothing that arrives or is clicked meanwhile replaces it.
    let quitting = s.after_save.leave == Some(Next::Quit)
        || waiting_leave(s.dialog.clone()) == Some(Next::Quit)
        || quits_after_reload(s);
    if quitting && next != Next::Quit {
        return;
    }
    // The newest leave is the one meant.
    s.after_save.leave = None;
    if !leaves_edits(s, &next) {
        run_next(s, tx, next);
        return;
    }
    if !matches!(next, Next::Close(_) | Next::Quit) {
        // A file asked for earlier would come in place of this one, and the edits are asked about again.
        supersede(s);
        stop_reload(s);
    }
    if is_saving_all(s) {
        s.after_save.leave = Some(next);
    } else {
        raise(s, Prompt::Unsaved(next));
    }
}

/// Carries out the answer to the open prompt. The prompt closes. A save or reload that fails puts
/// it back up, and a save that finds the file changed opens the Changed prompt, which remembers
/// what was to happen next. It also takes back an earlier answer that let the edits go, for a file
/// that is still being read.
pub fn answer(s: &mut State, tx: &mut Tx, answer: Answer) {
    let edited = s.doc.as_ref().filter(|doc| doc.is_dirty());
    let text = edited.map(|doc| doc.text().to_owned());
    let is_prompt = matches!(s.dialog, Some(Dialog::Prompt(_)));
    if is_prompt && !matches!(answer, Answer::Discard | Answer::Reload) {
        keep_edits(s);
        stop_reload(s);
    }
    match s.dialog.take() {
        // The answer decides what happens next, in place of anything that was waiting.
        Some(Dialog::Prompt(Prompt::Unsaved(next))) => match answer {
            Answer::Save => {
                s.after_save.leave = Some(next);
                save(s, tx);
            }
            Answer::Discard => {
                s.after_save = AfterSave::default();
                // The edits stay until what replaces them has loaded, so a failed open keeps
                // them. Quitting loads nothing, and would ask again.
                if next == Next::Quit {
                    s.doc = None;
                }
                s.let_go = text;
                run_next(s, tx, next);
                s.let_go = None;
            }
            // A save that was asked for still follows.
            _ => s.after_save.leave = None,
        },
        Some(Dialog::Prompt(Prompt::Changed(next))) => {
            s.after_save = AfterSave::default();
            let Some(path) = s.shown_path().map(Path::to_path_buf) else {
                return;
            };
            match answer {
                Answer::Overwrite => {
                    s.after_save.leave = next;
                    write(s, tx, path, true);
                }
                Answer::Reload => {
                    s.let_go = text;
                    request_load(s, tx, path, Purpose::Reload(next));
                }
                _ => {}
            }
        }
        other => s.dialog = other,
    }
}

/// Takes the prompts and forms about the shown document out of the dialogs, once another replaces it.
/// Returns the leave that was waiting in them.
pub(crate) fn drop_prompts(s: &mut State) -> Option<Next> {
    let next = waiting_leave(s.dialog.clone());
    let is_about = |dialog: &Dialog| matches!(dialog, Dialog::Prompt(_) | Dialog::Form(_));
    s.dialog = s.dialog.take().and_then(|shown| without(shown, is_about));
    next
}

/// Closes a form once the text of the document is another one: what it is about can be gone. Returns whether there
/// was one.
pub(crate) fn drop_form(s: &mut State) -> bool {
    let is_shown = matches!(s.dialog, Some(Dialog::Form(_)));
    let is_form = |dialog: &Dialog| matches!(dialog, Dialog::Form(_));
    s.dialog = s.dialog.take().and_then(|shown| without(shown, is_form));
    is_shown
}

/// `dialog` and those that wait behind it, without the ones that go.
fn without(dialog: Dialog, goes: impl Fn(&Dialog) -> bool + Copy) -> Option<Dialog> {
    if goes(&dialog) {
        return None;
    }
    let Dialog::Error(mut failure) = dialog else {
        return Some(dialog);
    };
    let then = failure.then.take().and_then(|then| without(*then, goes));
    failure.then = then.map(Box::new);
    Some(Dialog::Error(failure))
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
        Dialog::Form(_) | Dialog::Settings => None,
    }
}

/// Applies a file that was read again while it is shown. A file that holds what the document last
/// saw changes nothing, which includes the write of a save. Unsaved edits are kept, and the Changed
/// prompt asks what to do. Otherwise the document takes the file's text, with its scroll and caret
/// kept. Returns whether the view must be redrawn.
pub fn apply_disk(s: &mut State, loaded: Loaded) -> bool {
    mark_old(s);
    match s.doc.as_mut() {
        Some(doc) if doc.holds(&loaded.text, loaded.has_bom) => doc.clear_stale(),
        Some(doc) if doc.is_dirty() => {
            doc.mark_stale();
            let next = waiting_leave(s.dialog.clone());
            raise(s, Prompt::Changed(next));
            true
        }
        _ => {
            s.reload_shown(loaded);
            true
        }
    }
}

/// Asks before the app quits while the shown document has unsaved edits. Quitting waits for the
/// answer, which quits the app or keeps it open, or for the save that is writing them. Asked again
/// during that save, it offers the answer.
pub fn quit_request(s: &mut State, tx: &mut Tx) -> QuitResponse {
    if s.is_composing() {
        s.when_written(tx, |s, tx| {
            if quit_request(s, tx) != QuitResponse::Defer {
                tx.quit();
            }
        });
        return QuitResponse::Defer;
    }
    let response = quit_response(s);
    if response != QuitResponse::Defer {
        s.io.flush();
    } else if is_saving_all(s) && s.after_save.leave != Some(Next::Quit) {
        s.after_save.leave = Some(Next::Quit);
    } else {
        // Asked a second time, a save that does not end is not a reason to stay.
        raise(s, Prompt::Unsaved(Next::Quit));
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
    use crate::links::open::Followed;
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
            doc.set_caret(4);
            doc.paste("!");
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
        let followed = Followed {
            heading: None,
            shown: String::new(),
        };
        assert!(leaves_edits(
            &s,
            &Next::Follow(at("c.md"), followed.clone())
        ));
        assert!(!leaves_edits(&s, &Next::Follow(at("a.md"), followed)));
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
