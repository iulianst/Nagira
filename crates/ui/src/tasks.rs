//! The task boxes of Read mode, which can be checked and cleared there.

use nagira_core::history::StepKind;
use nagira_core::{ByteRange, Replacement};
use nagira_render::{TaskBox, reading_items};
use rune::{Link, Tx};

use crate::{State, edits};

/// The boxes of a row as what Rune takes for places to click, each with its byte in the document as its id. None if the
/// document is no file that can be saved.
pub(crate) fn box_links<'a>(
    s: &State,
    boxes: &'a [TaskBox],
) -> impl Iterator<Item = Link> + use<'a> {
    let is_file = s.doc.is_some() && s.shown_path().is_some();
    let boxes = if is_file { boxes } else { &[] };
    boxes.iter().map(|task| {
        let at = task.at.start as usize..task.at.end as usize;
        Link::new(at, task.source.start.to_string()).role("checkbox")
    })
}

/// Checks the box at byte `start` of the document, or clears it, and saves the file.
pub(crate) fn toggle(s: &mut State, start: u32, tx: &mut Tx) {
    let Some(doc) = &mut s.doc else {
        return;
    };
    let Some(made) = toggled(doc.text(), start) else {
        return;
    };
    // The mark keeps its length, so what is selected in the other modes stays where it was.
    let selection = (doc.edit.anchor, doc.edit.focus);
    if doc.replace(made).is_none() {
        return;
    }
    doc.record(StepKind::TaskBox);
    doc.set_selection(selection.0, selection.1);
    // The rows keep their places and heights, so they are not measured again.
    s.items = reading_items(doc.text());
    edits::save(s, tx);
}

/// The edit that changes the mark between the brackets at byte `start`. `None` if no box is there.
fn toggled(text: &str, start: u32) -> Option<Replacement> {
    let mark = start + 1;
    let found = text.get(start as usize..start as usize + 3)?;
    let is_checked = match found {
        "[x]" | "[X]" => true,
        "[ ]" | "[\t]" => false,
        _ => return None,
    };
    Some(Replacement {
        range: ByteRange::new(mark, mark + 1),
        text: if is_checked { " " } else { "x" }.to_owned(),
    })
}

#[cfg(test)]
mod tests;
