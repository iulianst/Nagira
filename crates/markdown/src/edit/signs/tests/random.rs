//! Compares what the lines of a block say of each form with what the parser reads in the whole document.

use std::ops::Range;

use nagira_core::newline::dominant;
use proptest::prelude::*;
use rune_markdown::{Event, Tag};

use super::super::*;
use super::document::{document, tex};
use crate::edit::Spot;
use crate::edit::signs::around::{STAND_INS, without_indents};
use crate::pieces::{Definitions, Piece, Split, split};
use crate::{Part, front_matter, math};

/// What the parser reads in a document, but for the place of the formula, as if that had no length.
#[derive(Debug, PartialEq)]
struct Whole {
    events: Vec<(String, Range<usize>)>,
    definitions: Definitions,
}

/// The formula in the place: its TeX and signs.
type Found = Option<(String, Signs)>;

/// Reads `form` in `place` of `text`. `None` if an event starts or ends in the place, or if it is in something else than
/// text.
fn whole(text: &str, place: &Range<usize>, form: &str) -> Option<(Whole, Found)> {
    let text = [&text[..place.start], form, &text[place.end..]].concat();
    let hole = place.start..place.start + form.len();
    let body = front_matter(&text).map_or(0, |(_, body)| body);
    // The parser does not say where the `\` of an escape is.
    if body > hole.start || math::is_escaped(&text, hole.start) {
        return None;
    }
    let outside = |at: usize| match at {
        at if at <= hole.start => Some(at),
        at if at >= hole.end => Some(at - hole.len()),
        _ => None,
    };
    let mut events: Vec<(String, Range<usize>)> = vec![(String::new(), 0..body)];
    let mut found = None;
    for (part, range) in math::parts_of_fields(&text[body..]) {
        let range = range.start + body..range.end + body;
        let is_apart = range.end <= hole.start || hole.end <= range.start;
        let event = match part {
            Part::Formula { tex, signs, .. } if range == hole => {
                found = Some((tex, signs));
                continue;
            }
            Part::Formula { source, .. } if is_apart => source,
            Part::Event(Event::Text(_)) => {
                let parts = [
                    range.start..range.end.min(hole.start),
                    range.start.max(hole.end)..range.end,
                ];
                for part in parts.into_iter().filter(|part| part.start < part.end) {
                    let part = outside(part.start)?..outside(part.end)?;
                    match events.last_mut() {
                        Some((kind, last)) if kind == "text" && last.end == part.start => {
                            last.end = part.end;
                        }
                        _ => events.push(("text".to_owned(), part)),
                    }
                }
                continue;
            }
            // The text of an image shows no formula.
            Part::Event(Event::Start(Tag::Image { .. })) if !is_apart => return None,
            // A link or image with a formula beside it is read again, and loses its type and title, which nothing shows.
            Part::Event(Event::Start(Tag::Link { dest_url, .. })) => {
                format!("link {dest_url:?}")
            }
            Part::Event(Event::Start(Tag::Image { dest_url, .. })) => {
                format!("image {dest_url:?}")
            }
            Part::Event(event @ (Event::Start(_) | Event::End(_))) => format!("{event:?}"),
            Part::Event(event) if is_apart => format!("{event:?}"),
            _ => return None,
        };
        events.push((event, outside(range.start)?..outside(range.end)?));
    }
    let definitions = split(&text).definitions;
    Some((
        Whole {
            events,
            definitions,
        },
        found,
    ))
}

/// Whether `form` works in the whole document. All else has to be as with the formula that is there now, or as with the
/// first of what stands for one that the parser reads as text or as a formula.
fn is_right(text: &str, place: &Range<usize>, form: &Form) -> bool {
    let now = whole(text, place, &text[place.clone()]).filter(|(_, found)| found.is_some());
    let stand_in = || STAND_INS.iter().find_map(|new| whole(text, place, new));
    let read = whole(text, place, &form.source);
    let (Some((plain, _)), Some((read, Some((tex, signs))))) = (now.or_else(stand_in), read) else {
        return false;
    };
    plain == read
        && signs == form.signs
        && without_indents(&tex) == without_indents(&form.tex.text().replace('\0', "\u{fffd}"))
}

/// The paragraph or heading that has `place` in its text.
fn piece_at(split: &Split, place: &Range<usize>) -> Option<usize> {
    let starts = |piece: &Piece| piece.range.start as usize <= place.start;
    let index = split.pieces.partition_point(starts).checked_sub(1)?;
    let Piece { content, kind, .. } = &split.pieces[index];
    let is_in = content.start as usize <= place.start && place.end <= content.end as usize;
    (is_in && kind.has_words()).then_some(index)
}

/// Checks all forms of `tex` in the place that `shown` marks, which has `now` in it.
fn check(shown: &str, now: &str, first: Signs, tex: &str, edited: usize) -> Result<(), String> {
    let start = shown.find('¦').expect("the place is marked");
    let text = shown.replace('¦', now);
    let split = split(&text);
    let place = start..start + now.len();
    let Some(piece) = piece_at(&split, &place) else {
        return Ok(());
    };
    let at = Spot {
        text: &text,
        ending: dominant(&text),
        split: &split,
        piece,
    };
    let around = Around { at, place };
    let mut tex = Tex::new(tex, at.ending, &around.prefix(), 0);
    let count = tex.lines.len();
    for (at, line) in tex.lines.iter_mut().enumerate() {
        line.is_edited = at == edited % count;
    }
    let tex = tex.without_empty_lines(first);
    let Some(lines) = around.lines() else {
        // A table can come only from what stands for the formula.
        let is_text = STAND_INS.iter().any(|new| {
            let plain = super::split(&shown.replace('¦', new));
            piece_at(&plain, &(start..start + new.len())).is_some()
        });
        let form = Form::new(Signs::Ticks(1), tex, None);
        return if is_text && is_right(&text, &around.place, &form) {
            Err(format!("{:?} works in {shown:?}, now {now:?}", form.source))
        } else {
            Ok(())
        };
    };
    let texts = [tex.clone(), tex.without_waiting(first)];
    for form in forms(&lines, first, texts, None) {
        let (here, there) = (lines.have(&form), is_right(&text, &around.place, &form));
        if here != there {
            return Err(format!(
                "{here} but {there} in the document: {:?} in {shown:?}, now {now:?}",
                form.source
            ));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn a_form_works_as_in_the_whole_document(
        shown in document(),
        now in prop::sample::select(vec![",", ", ,", "$x$", "$`x`$", "$$x$$", "$$\nx\n$$"]),
        first in prop::sample::select(vec![Signs::Dollar, Signs::Dollars, Signs::Ticks(1), Signs::Ticks(2)]),
        tex in tex(),
        edited in 0_usize..6,
    ) {
        check(&shown, now, first, &tex, edited).map_err(TestCaseError::fail)?;
    }
}
