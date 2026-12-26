//! Unsaved edits to the shown document: saving them, the prompts asked before they are left behind,
//! and a file that changes on disk under them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nagira_i18n::Message;
use rune::{Chord, KeyEvent, QuitResponse, Tx};

use crate::dialog::{Answer, Changed, Dialog, Next, Prompt};
use crate::document::{Document, Seen};
use crate::files::{read_again, take_early};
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
    s.request.keep_edits();
    let Some(path) = s.shown_path().map(Path::to_path_buf) else {
        return;
    };
    let Some(doc) = s.doc.as_mut() else {
        return;
    };
    // A save ends a run of typing also when nothing is written for it now.
    doc.end_run();
    if doc.is_saving() {
        s.save_again = Some(doc.text().to_owned());
    } else if doc.is_dirty() {
        write(s, tx, path, false);
    } else {
        go_on(s, tx);
    }
}

/// Asks for the document to be written to `path`, over what the user was asked about with `overwrite`.
fn write(s: &mut State, tx: &mut Tx, path: PathBuf, overwrite: bool) {
    let number = s.request.next_number();
    let Some(doc) = s.doc.as_mut() else {
        return;
    };
    let write = doc.start_save(number, overwrite);
    s.submit(
        tx,
        Job::Save {
            path,
            write,
            overwrite,
        },
    );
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

/// Takes the end of a save. A failure is shown and the edits are kept. What waits for the save goes ahead once
/// everything is written.
pub(crate) fn saved(s: &mut State, tx: &mut Tx, end: SaveEnd) {
    let shown = s.shown_path() == Some(end.path.as_path());
    let Some(doc) = s
        .doc
        .as_mut()
        .filter(|doc| shown && doc.is_latest_save(end.number))
    else {
        // The document was left while it was written, or a later save supersedes this one.
        if let Saved::Failed(err) = end.outcome {
            s.report(Message::SaveFailed, &err);
        }
        return;
    };
    // A reload that was asked for since the save stands, and asks itself if it has to.
    let is_reading_again = s.request.is_reading_again();
    match end.outcome {
        Saved::Written => {
            doc.saved(end.text);
            if s.save_again.take().is_some() {
                save(s, tx);
            } else {
                go_on(s, tx);
            }
        }
        Saved::Changed(seen) => {
            doc.not_saved();
            s.save_again = None;
            if is_reading_again {
                doc.mark_stale();
            } else {
                ask_about_change(s, seen);
            }
        }
        Saved::Failed(err) => {
            doc.not_saved();
            let version = doc.told_version().filter(|_| doc.is_stale()).cloned();
            s.save_again = None;
            s.report(Message::SaveFailed, &err);
            match version.filter(|_| end.overwrite && !is_reading_again) {
                Some(version) => raise_changed(s, version, false),
                None => go_on(s, tx),
            }
        }
    }
}

/// Whether the saves asked for write every edit, so a leave only has to wait for them.
fn is_saving_all(s: &State) -> bool {
    let queued = s.save_again.as_deref();
    s.doc.as_ref().is_some_and(|doc| doc.will_write_all(queued))
}

/// Puts `prompt` up, below any failure being shown and in place of anything else.
fn raise(s: &mut State, prompt: Prompt) {
    place_under(&mut s.dialog, Dialog::Prompt(prompt));
}

/// Notes that the file has something else than the document last saw, and asks what to do about the edits.
pub(crate) fn ask_about_change(s: &mut State, seen: Seen) {
    if let Some(doc) = &s.doc {
        let version = Arc::new(seen);
        let is_again = doc.told_version().is_some_and(|told| *told != version);
        raise_changed(s, version, is_again);
    }
}

/// Asks what to do about the edits to a file that changed to `version`. What waited, also for another answer, waits for
/// this one. A question that is up already stays with its version, since the user may be answering it: Overwrite finds
/// the newer one and asks again. The document keeps the version that the question tells of.
fn raise_changed(s: &mut State, version: Arc<Seen>, is_again: bool) {
    s.request.take_reading_again();
    let (version, is_again) = match question(s.dialog.as_ref()) {
        Some(Prompt::Changed(asked)) => (asked.version.clone(), asked.is_again),
        _ => (version, is_again),
    };
    if let Some(doc) = &mut s.doc {
        doc.tell_stale(version.clone());
    }
    if let Some(next) = question(s.dialog.as_ref()).and_then(Prompt::next).cloned() {
        s.request.put(next);
    }
    let next = s.request.take_waiting();
    raise(
        s,
        Prompt::Changed(Changed {
            next,
            version,
            is_again,
        }),
    );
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

/// Whether a quit waits. It stands: nothing that is clicked or dropped meanwhile replaces it.
pub(crate) fn is_quitting(s: &State) -> bool {
    let asked = question(s.dialog.as_ref()).and_then(Prompt::next);
    [s.request.leave(), asked].contains(&Some(&Next::Quit))
}

/// Drops what was asked for before, for a file that is asked for now. A question about a file that changed stays.
pub(crate) fn supersede(s: &mut State) {
    s.request.supersede();
    supersede_question(s);
}

/// Drops what waits for the answer. A question about edits goes with it, and one about a file that changed stays.
fn supersede_question(s: &mut State) {
    if let Some(Prompt::Changed(asked)) = take_question(s) {
        raise(
            s,
            Prompt::Changed(Changed {
                next: None,
                ..asked
            }),
        );
    }
}

/// Does `next`, which the user asks for now, unless it would leave unsaved edits behind. Edits being saved are waited
/// for; for others the Unsaved prompt asks first.
pub fn leave_or_run(s: &mut State, tx: &mut Tx, next: Next) {
    s.when_written(tx, |s, tx| {
        if is_quitting(s) && next != Next::Quit {
            return;
        }
        if next.file().is_some() {
            supersede(s);
        }
        advance(s, tx, next);
    });
}

/// Goes on with what waits, if nothing holds it up any more. Every event that can end a wait ends with this.
pub(crate) fn go_on(s: &mut State, tx: &mut Tx) {
    // Edits that are gone or written need no answer.
    let is_answered = matches!(question(s.dialog.as_ref()), Some(Prompt::Unsaved(_)))
        && !s.doc.as_ref().is_some_and(Document::is_dirty);
    if is_answered {
        end_question(s);
    }
    if is_held_up(s) || !s.request.is_waiting() {
        return;
    }
    s.when_written(tx, |s, tx| {
        // A question can have come up while text was composed.
        if !is_held_up(s)
            && let Some(next) = s.request.take_waiting()
        {
            advance(s, tx, next);
        }
    });
}

/// Whether what waits has to wait for an answer, or until the shown file is read again.
fn is_held_up(s: &State) -> bool {
    question(s.dialog.as_ref()).is_some() || s.request.is_reading_again()
}

/// Does `next`, or has it wait for the save that writes the edits, or for the answer to a question about them.
fn advance(s: &mut State, tx: &mut Tx, next: Next) {
    if !leaves_edits(s, &next) {
        run_next(s, tx, next, None);
    } else if is_saving_all(s) {
        s.request.put(next);
    } else {
        ask_about_edits(s, next);
    }
}

/// Asks what to do about the edits that `next` would leave behind. For another file, that takes back an earlier answer.
fn ask_about_edits(s: &mut State, next: Next) {
    s.request.drop_leave();
    if next.file().is_some() {
        s.request.keep_edits();
    }
    raise(s, Prompt::Unsaved(next));
}

/// Carries out the answer to the open prompt, if it is one of its own. The prompt closes. A save or reload that fails
/// puts it back up, and a save that finds the file changed opens the Changed prompt, which remembers what was to happen
/// next. Only Discard and Reload let the edits go, as they are now, and any other answer takes that back.
pub fn answer(s: &mut State, tx: &mut Tx, answer: Answer) {
    let is_own = |dialog: &mut Dialog| matches!(dialog, Dialog::Prompt(prompt) if prompt.answers().contains(&answer));
    let Some(Dialog::Prompt(prompt)) = s.dialog.take_if(is_own) else {
        return;
    };
    let let_go = match answer {
        Answer::Discard | Answer::Reload => s.doc.as_ref().map(|doc| doc.edit.content_revision()),
        Answer::Save | Answer::Overwrite | Answer::Cancel => {
            s.request.keep_edits();
            None
        }
    };
    if answer == Answer::Cancel {
        // A save that was asked for still follows.
        go_on(s, tx);
        return;
    }
    if answer != Answer::Save {
        s.save_again = None;
    }
    match prompt {
        Prompt::Unsaved(next) if answer == Answer::Save => {
            s.request.put(next);
            save(s, tx);
        }
        Prompt::Unsaved(next) => {
            // The edits stay until what replaces them has loaded, so a failed open keeps
            // them. Quitting loads nothing, and would ask again.
            if next == Next::Quit {
                s.doc = None;
            }
            run_next(s, tx, next, let_go);
        }
        Prompt::Changed(asked) => {
            if let Some(next) = asked.next {
                s.request.put(next);
            }
            if answer == Answer::Reload {
                read_again(s, tx, let_go);
            } else if let Some(path) = s.shown_path().map(Path::to_path_buf) {
                if let Some(doc) = &mut s.doc {
                    doc.tell_stale(asked.version);
                }
                write(s, tx, path, true);
            }
        }
    }
}

/// The question that is up, also below a failure.
fn question(dialog: Option<&Dialog>) -> Option<&Prompt> {
    match dialog? {
        Dialog::Prompt(prompt) => Some(prompt),
        Dialog::Error(failure) => question(failure.then.as_deref()),
        Dialog::Form(_) | Dialog::Settings => None,
    }
}

/// Takes the question out of the dialogs.
fn take_question(s: &mut State) -> Option<Prompt> {
    let prompt = question(s.dialog.as_ref()).cloned()?;
    let is_prompt = |dialog: &Dialog| matches!(dialog, Dialog::Prompt(_));
    s.dialog = s.dialog.take().and_then(|shown| without(shown, is_prompt));
    Some(prompt)
}

/// Takes the question away, which has nothing to ask about any more. What waited for its answer waits on.
pub(crate) fn end_question(s: &mut State) {
    if let Some(next) = take_question(s).as_ref().and_then(Prompt::next) {
        s.request.put(next.clone());
    }
}

/// Takes the file at `closed` out of the question, so that no answer brings it back. One about edits has nothing left to
/// ask then.
pub(crate) fn forget(s: &mut State, closed: &Path) {
    let asked = question(s.dialog.as_ref()).and_then(Prompt::next);
    if asked.and_then(Next::file) == Some(closed) {
        supersede_question(s);
    }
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

/// Applies a file that was read while it is shown. What the user asked to be read again is taken from it. A file that
/// holds what the document last saw changes nothing, which includes the write of a save. A question about a change stays
/// then, since what was read can be older than the change. Unsaved edits are kept, and the Changed prompt asks what to
/// do. Otherwise the document takes the file's text, with its scroll and caret
/// kept. Returns whether the view must be redrawn. What waited can go on then.
pub fn apply_disk(s: &mut State, loaded: Loaded) -> bool {
    let Some(loaded) = take_early(s, loaded) else {
        return true;
    };
    match s.doc.as_mut() {
        Some(doc) if doc.holds(&loaded.text, loaded.has_bom) => doc.clear_stale(),
        Some(doc) if doc.is_dirty() => {
            let Loaded { text, has_bom, .. } = loaded;
            ask_about_change(s, Seen::Text { text, has_bom });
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
    } else if is_saving_all(s) && question(s.dialog.as_ref()).is_none() && !is_quitting(s) {
        s.request.put(Next::Quit);
    } else {
        // Asked a second time, a save that does not end is not a reason to stay.
        ask_about_edits(s, Next::Quit);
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
