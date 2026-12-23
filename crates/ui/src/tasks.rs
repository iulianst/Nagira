//! The task boxes of Read mode, which can be checked and cleared there.

use nagira_core::history::StepKind;
use nagira_core::{ByteRange, Replacement};
use nagira_render::Item;
use rune::{El, Link, Tx};

use crate::{State, edits};

/// Makes the boxes in the row `drawn` of `item` ones to click, if the document is a file that can be saved.
pub(crate) fn with_boxes(s: &State, item: &Item, drawn: El) -> El {
    let Item::Row(row) = item else {
        return drawn;
    };
    if row.boxes.is_empty() || s.doc.is_none() || s.shown_path().is_none() {
        return drawn;
    }
    let links = row.boxes.iter().map(|task| {
        let at = task.at.start as usize..task.at.end as usize;
        Link::new(at, task.source.start.to_string()).role("checkbox")
    });
    links.fold(drawn, El::link).on_link(|s, id, tx| {
        if let Ok(start) = id.parse() {
            toggle(s, start, tx);
        }
    })
}

/// Checks the box at byte `start` of the document, or clears it, and saves the file.
fn toggle(s: &mut State, start: u32, tx: &mut Tx) {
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
    s.items = nagira_render::items(&nagira_markdown::parse(doc.text()));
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
