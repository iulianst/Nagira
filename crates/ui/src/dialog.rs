//! The dialogs over the window: the settings dialog, and the prompts that ask before unsaved edits
//! are left, replaced or thrown away.

use std::path::PathBuf;

use nagira_i18n::{Localizer, Message};
use rune::tok::{self, type_};
use rune::{El, Tx, col, row, text};

use crate::{State, choice, edits, scrim};

/// The dialog over the window, when one is open. A dialog covers the window and takes its keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// The settings dialog: theme and accent.
    Settings,
    /// A question about the document's unsaved edits.
    Prompt(Prompt),
}

/// A question about the shown document's unsaved edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// The edits are unsaved and `Next` would leave them behind. Answered by saving or discarding
    /// the edits, and then doing `Next`; or by cancelling, which keeps the edits.
    Unsaved(Next),
    /// The file changed on disk while the document has unsaved edits. Answered by overwriting the
    /// file with the edits, by reloading the file and dropping the edits, or by cancelling.
    Changed,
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
            Self::Changed => localizer.text_with(Message::ChangedQuestion, &[("name", name)]),
        }
    }

    /// The buttons, the first one the default answer.
    fn answers(&self) -> &'static [Answer] {
        match self {
            Self::Unsaved(_) => &[Answer::Save, Answer::Discard, Answer::Cancel],
            Self::Changed => &[Answer::Overwrite, Answer::Reload, Answer::Cancel],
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
        .on_press(move |s: &mut State, tx: &mut Tx| edits::answer(s, tx, answer))
    });
    let card = col()
        .key("prompt-dialog")
        .role("dialog")
        .label(question.clone())
        .modal(true, crate::close_dialog)
        .w(PROMPT_WIDTH)
        .padding(PROMPT_PAD)
        .gap(PROMPT_GAP)
        .radius(PROMPT_RADIUS)
        .fill(t.card)
        .border(PROMPT_BORDER, t.separator)
        .child(text(question).font(type_::BODY).color(t.text).wrap())
        .child(row().w_full().gap(crate::CHOICE_GAP).children(buttons));
    scrim("prompt-scrim", card)
}
