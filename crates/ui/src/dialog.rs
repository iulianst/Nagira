//! The dialogs over the window: the settings dialog, the forms of the page, and the prompts that ask before
//! unsaved edits are left, replaced or thrown away.

use std::path::PathBuf;

use nagira_i18n::{Localizer, Message};
use rune::tok::{self, type_};
use rune::{El, Tx, col, row, text};

use crate::form::Form;
use crate::links::open::Followed;
use crate::links::{hear_presses, is_rest_of_click, remember_click};
use crate::{State, choice, edits, scrim};

/// The dialog over the window, when one is open. A dialog covers the window and takes its keys.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    /// The settings dialog: theme and accent.
    Settings,
    /// A question about the document's unsaved edits.
    Prompt(Prompt),
    /// The form of a link, or of the language of code.
    Form(Form),
    /// Something the app could not do.
    Error(Failure),
}

/// What went wrong, and the dialog that was open when it did, which returns once this is closed.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    /// What could not be done, in the user's language.
    pub what: Message,
    /// The system's account of why.
    pub detail: String,
    /// The dialog to go back to.
    pub then: Option<Box<Dialog>>,
}

/// A question about the shown document's unsaved edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// The edits are unsaved and `Next` would leave them behind. Answered by saving or discarding
    /// the edits, and then doing `Next`; or by cancelling, which keeps the edits.
    Unsaved(Next),
    /// The file changed on disk while the document has unsaved edits. Answered by overwriting the
    /// file with the edits, or by reloading the file and dropping the edits, and then doing the
    /// leave that was waiting, if any; or by cancelling.
    Changed(Option<Next>),
}

/// What a leave of the shown document does, once its unsaved edits are answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Show the listed file at `path`.
    Show(PathBuf),
    /// Close the listed file at `path`.
    Close(PathBuf),
    /// Open the file at `path`, listing it and showing it.
    Open(PathBuf),
    /// Open the file at `path` for a link, and go to its heading.
    Follow(PathBuf, Followed),
    /// Quit the app.
    Quit,
}

/// A button of a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Save the edits to the file.
    Save,
    /// Throw the edits away.
    Discard,
    /// Write the edits over the file, which changed on disk.
    Overwrite,
    /// Take the file as it is on disk, and throw the edits away.
    Reload,
    /// Keep the edits and close the prompt.
    Cancel,
}

impl Answer {
    /// The button's text.
    const fn message(self) -> Message {
        match self {
            Self::Save => Message::Save,
            Self::Discard => Message::Discard,
            Self::Overwrite => Message::Overwrite,
            Self::Reload => Message::ReloadFromDisk,
            Self::Cancel => Message::Cancel,
        }
    }
}

impl Prompt {
    /// The question, about the shown file `name`.
    fn question(&self, localizer: &Localizer, name: &str) -> String {
        match self {
            Self::Unsaved(_) => localizer.text_with(Message::UnsavedQuestion, &[("name", name)]),
            Self::Changed(_) => localizer.text_with(Message::ChangedQuestion, &[("name", name)]),
        }
    }

    /// The buttons, the first one the default answer.
    fn answers(&self) -> &'static [Answer] {
        match self {
            Self::Unsaved(_) => &[Answer::Save, Answer::Discard, Answer::Cancel],
            Self::Changed(_) => &[Answer::Overwrite, Answer::Reload, Answer::Cancel],
        }
    }
}

/// Width of a prompt card, in points.
const PROMPT_WIDTH: f32 = 360.0;
/// Inner padding of a prompt card, in points.
const PROMPT_PAD: f32 = 18.0;
/// Space between a prompt's question and its buttons, in points.
const PROMPT_GAP: f32 = 16.0;
/// Corner radius of a prompt card, in points.
const PROMPT_RADIUS: f32 = 10.0;
/// Border width of a prompt card, in points.
const PROMPT_BORDER: f32 = 1.0;
/// The most lines of a failure's detail. With them the button is still in a window 600 points high.
const DETAIL_LINES: f32 = 24.0;
/// The height that a failure takes without its detail, in points, with some space around it.
const FAILURE_HEIGHT: f32 = 200.0;
/// The height of a line of the detail, in points, with letters of tall scripts.
const DETAIL_LINE_HEIGHT: f32 = 16.0;

/// The failure over the window, which is `height` points high: what went wrong, why, and a button that closes it.
pub fn error_scrim(
    s: &State,
    failure: &Failure,
    t: &tok::Theme,
    link: rune::Color,
    height: f32,
) -> El {
    // A phone on its side has little height.
    let lines = (height - FAILURE_HEIGHT) / DETAIL_LINE_HEIGHT;
    let what = s.localizer.text(failure.what);
    let ok = choice(
        "error-ok".to_owned(),
        s.localizer.text(Message::Ok),
        true,
        link,
        t,
    )
    .grow(1.0)
    .on_press(close_failure);
    let card = hear_presses(card("error-dialog", what.clone()))
        .modal_tx(true, close_failure)
        .child(text(what).font(type_::BODY).color(t.text).wrap())
        .child(
            text(failure.detail.clone())
                .font(type_::LABEL)
                .color(t.text_secondary)
                // An address or a path can be one long word.
                .wrap_anywhere()
                .max_lines(lines.clamp(1.0, DETAIL_LINES) as usize),
        )
        .child(row().w_full().child(ok));
    scrim("error-scrim", styled(card, t))
}

/// Closes the failure.
fn close_failure(s: &mut State, tx: &mut Tx) {
    once(s, tx, |s, _| crate::close_dialog(s));
}

/// Does what a press on a dialog asks, unless it is the rest of a double click that brought the dialog up. The rest of a
/// double click that ends the dialog presses nothing in the next one or on the page.
fn once(s: &mut State, tx: &mut Tx, act: impl FnOnce(&mut State, &mut Tx)) {
    if !is_rest_of_click(s, tx) {
        act(s, tx);
        remember_click(s, tx);
    }
}

/// An empty modal card keyed `key` and named `label`.
pub(crate) fn card(key: &str, label: String) -> El {
    col()
        .key(key)
        .role("dialog")
        .label(label)
        .modal(true, crate::close_dialog)
        .w(PROMPT_WIDTH)
        .padding(PROMPT_PAD)
        .gap(PROMPT_GAP)
        .radius(PROMPT_RADIUS)
}

/// A card's colors.
pub(crate) fn styled(card: El, t: &tok::Theme) -> El {
    card.fill(t.card).border(PROMPT_BORDER, t.separator)
}

/// The prompt over the window: its question and buttons on a card, over a scrim. The card is modal,
/// so Escape cancels it.
pub fn prompt_scrim(s: &State, prompt: &Prompt, t: &tok::Theme, link: rune::Color) -> El {
    let name = s.shown_path().map(crate::file_name).unwrap_or_default();
    let question = prompt.question(&s.localizer, &name);
    let buttons = prompt.answers().iter().enumerate().map(|(index, answer)| {
        let answer = *answer;
        choice(
            format!("prompt-{answer:?}"),
            s.localizer.text(answer.message()),
            index == 0,
            link,
            t,
        )
        .grow(1.0)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            once(s, tx, |s, tx| edits::answer(s, tx, answer));
        })
    });
    let card = hear_presses(card("prompt-dialog", question.clone()))
        .modal_tx(true, |s: &mut State, tx| {
            once(s, tx, |s, tx| edits::answer(s, tx, Answer::Cancel));
        })
        .child(text(question).font(type_::BODY).color(t.text).wrap())
        .child(row().w_full().gap(crate::CHOICE_GAP).children(buttons));
    scrim("prompt-scrim", styled(card, t))
}

#[cfg(test)]
mod tests;
