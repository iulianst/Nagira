//! A formula that is only one if those beside it get other signs too.

use std::ops::Range;

use nagira_core::ByteRange;

use crate::edit::beside::{Made, Plan, keep_formulas};
use crate::edit::shown::{FORMATS, read};
use crate::edit::signs::{Around, Choice, Form, Tex, choose, whole_forms};
use crate::edit::{Edited, Kept, Shifted, Spot};
use crate::inline::{InlineKind, Signs, inlines_with_math};

/// Why [`write`] writes nothing.
pub(super) enum No {
    /// Nothing is left but what waits.
    Tex,
    /// No signs hold the TeX there.
    Signs,
}

/// Writes `tex` in the place of `around` in the first form that works. If none does, the formulas beside it get other
/// signs in the same edit. Gives the edit of the text that the formula is in, and the form.
pub(super) fn write(
    around: &Around<'_>,
    first: Signs,
    tex: Tex,
    padded: Option<u32>,
) -> Result<(Edited, Form), No> {
    match choose(around, first, tex.clone(), padded) {
        Choice::Written(form) => {
            let place = around.place.clone();
            let edited = around.at.changed(place, &form.source, form.caret);
            Ok((edited, form))
        }
        Choice::Empty => Err(No::Tex),
        Choice::None => {
            let forms = whole_forms(around, first, tex, padded).into_iter();
            let mut written = forms.filter_map(|form| Some((with_others(around, &form)?, form)));
            written.next().ok_or(No::Signs)
        }
    }
}

/// The edit that puts `form` in its place and gives the formulas beside it the signs that they need then.
fn with_others(around: &Around<'_>, form: &Form) -> Option<Edited> {
    let at = around.at;
    let gone = ByteRange::new(around.place.start as u32, around.place.end as u32);
    let plan = Plan {
        pieces: at.piece..at.piece + 1,
        gone,
        linked: None,
        typed: &[&form.source],
        kept: &Kept::default(),
        made: Made::IfOneMore,
    };
    let shifted = keep_formulas(at.text, at.split, &plan, &|ground| {
        let place = ground.range(gone);
        let (start, end) = (place.start as usize, place.end as usize);
        let edited = ground
            .spot(at)
            .changed(start..end, &form.source, form.caret);
        let end = place.start + form.source.len() as u32;
        Some(Shifted {
            edited,
            range: ByteRange::new(place.start, end),
        })
    })?;
    let edited = Edited {
        kept: Kept::default(),
        ..shifted.edited
    };
    let is_right = works_after(around, &edited, usize_range(shifted.range), form)?;
    is_right.then_some(edited)
}

/// Whether the text after `edited` has the formula `form` in `place`, and all else as without it.
fn works_after(
    before: &Around<'_>,
    edited: &Edited,
    place: Range<usize>,
    form: &Form,
) -> Option<bool> {
    let at = before.at;
    let made = &edited.made;
    let text = made.apply(at.text)?;
    let mut split = at.split.clone();
    // The edit is within the text of this piece.
    let longer = |end: u32| end + made.text.len() as u32 - made.range.len();
    for (index, piece) in split.pieces.iter_mut().enumerate().skip(at.piece) {
        if index > at.piece {
            piece.range.start = longer(piece.range.start);
            piece.content.start = longer(piece.content.start);
        }
        piece.range.end = longer(piece.range.end);
        piece.content.end = longer(piece.content.end);
    }
    let around = Around {
        at: Spot {
            text: &text,
            split: &split,
            ..at
        },
        place,
    };
    // With another formula in its label, a link goes or has the address of another definition.
    let is_same = looks(&around) == looks(before) && links(&around) == links(before);
    Some(is_same && around.has(form))
}

/// The addresses of the links in the text.
fn links(around: &Around<'_>) -> Vec<String> {
    let at = around.at;
    let inlines = inlines_with_math(at.text, at.piece(), &at.split.definitions);
    let links = inlines.into_iter().filter_map(|inline| match inline.kind {
        InlineKind::Link { dest } => Some(dest),
        _ => None,
    });
    links.collect()
}

/// What the text around the place shows, and its formats, code and links.
fn looks(around: &Around<'_>) -> Vec<(String, [bool; FORMATS + 2])> {
    let Around { at, place } = around;
    let shown = read(at.text, at.piece(), &at.split.definitions).shown;
    let around = shown
        .into_iter()
        .filter(|shown| shown.range.end <= place.start || place.end <= shown.range.start);
    let looks = around.map(|shown| {
        let [strong, emphasis, struck] = shown.formats.map(|marks| marks.is_some());
        let looks = [
            strong,
            emphasis,
            struck,
            shown.code.is_some(),
            shown.link.is_some(),
        ];
        (shown.text.into_owned(), looks)
    });
    looks.collect()
}

fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}
