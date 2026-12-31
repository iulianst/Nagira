//! The commands that format text, on random ranges of random documents.

#[path = "common/checks.rs"]
mod checks;
mod common;
#[path = "common/events.rs"]
mod events;
#[path = "common/math.rs"]
mod math;
#[path = "common/words.rs"]
mod words;

use checks::no_new_breaks;
use common::blocks::{Kind, beside};
use common::{files, nested};
use events::reads_as;
use math::{both_with_plain_formulas, with_plain_formulas};
use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{
    Format, IMAGE, Kept, Reading, Spot, format_state, formats_at, insert, read, set_format,
};
use nagira_markdown::{Piece, Split, split};
use proptest::prelude::*;
use words::{Look, is_words, looks, paragraph, place, same_source, words};

const FORMATS: [Format; 4] = [
    Format::Strong,
    Format::Emphasis,
    Format::Strikethrough,
    Format::Code,
];

/// What the marks of [`FORMATS`] are called in the events of the parser.
const MARKS: [&str; 4] = ["Strong", "Emphasis", "Strikethrough", "Code"];

/// Where inline code is in [`FORMATS`] and in what [`looks`] gives.
const CODE: usize = 3;

/// Words beside which a letter can have any format.
const SIMPLE: [&str; 8] = [
    "a", "b c", "*x*", "**x y**", "~~x y~~", "`x y`", "[x y](u)", "é",
];

/// A selected document before and after a command.
struct Case<'a> {
    text: &'a str,
    split: &'a Split,
    range: ByteRange,
    format: usize,
}

/// Checks that the source is the same but for the marks. Inline code can have other characters for the same text, and a
/// line break less right inside its backticks, so only the kinds of line breaks count there.
fn other_marks_only(text: &str, after: &str, format: usize) -> Result<(), String> {
    if format == CODE {
        return no_new_breaks(text, after);
    }
    let without_marks = |text: &str| with_plain_formulas(text).replace(['*', '_', '~'], "");
    if without_marks(text) == without_marks(after) {
        return Ok(());
    }
    Err(format!("more than the marks changed:\n{text:?}\n{after:?}"))
}

impl Case<'_> {
    fn check(&self) -> Result<(), String> {
        let Self {
            text,
            split: before,
            range,
            format,
        } = *self;
        let state = format_state(text, before, range, FORMATS[format]);
        let Some(shifted) = set_format(text, before, range, FORMATS[format]) else {
            // Without a word at the caret the state is that of the text typed next.
            return if state.can_apply && !range.is_empty() {
                Err(format!("it does nothing: {text:?} {range:?}"))
            } else {
                Ok(())
            };
        };
        let after = shifted.edited.made.apply(text).ok_or("it does not fit")?;
        let fail = |what: &str| {
            let format = FORMATS[format];
            Err(format!("{format:?} {range:?} {what}:\n{text:?}\n{after:?}"))
        };
        if !state.can_apply {
            return fail("the state says that it cannot apply");
        }
        let backslashes = [text, after.as_str()].map(|text| text.matches('\\').count());
        if backslashes[1] > backslashes[0] || (format != CODE && backslashes[0] != backslashes[1]) {
            return fail("another backslash");
        }
        other_marks_only(text, &after, format)?;
        let split = split(&after);
        if split.pieces.len() != before.pieces.len() || split.definitions != before.definitions {
            return fail("other blocks");
        }
        let mut selected = [String::new(), String::new()];
        for (was, is) in before.pieces.iter().zip(&split.pieces) {
            if (was.kind, &was.levels) != (is.kind, &is.levels) {
                return fail("another kind of block");
            }
            let source = |text: &str, piece: &Piece| {
                text[piece.range.start as usize..piece.range.end as usize].to_owned()
            };
            let is_selected = was.range.start < range.end && range.start < was.range.end;
            if !is_words(was) || !is_selected {
                if source(text, was) != source(&after, is) {
                    return fail("a block that is not selected changed");
                }
                continue;
            }
            let old = read(text, was, &before.definitions);
            let new = read(&after, is, &split.definitions);
            let (html, html_before) = (new.html.len(), old.html.len());
            if html > html_before || (format != CODE && html < html_before) {
                return fail("other HTML");
            }
            // HTML in new code is text, but what the selection does not touch stays HTML.
            let is_apart = |html: &&std::ops::Range<usize>| {
                html.end < range.start as usize || (range.end as usize) < html.start
            };
            if html < old.html.iter().filter(is_apart).count() {
                return fail("HTML that is not selected is text");
            }
            self.check_looks(&old, &looks(&new), state.is_on)
                .and_then(|()| same_source((text, &old), (&after, &new)))
                .or_else(|what| fail(&what))?;
            for ((reading, range), out) in [(&old, range), (&new, shifted.range)]
                .into_iter()
                .zip(&mut selected)
            {
                let is_in = |place: &std::ops::Range<usize>| {
                    place.start < range.end as usize && (range.start as usize) < place.end
                };
                let shown = reading.shown.iter().filter(|shown| is_in(&shown.range));
                out.extend(shown.map(|shown| shown.text.as_ref()));
            }
        }
        if !range.is_empty() && selected[0] != selected[1] {
            return fail("another selection");
        }
        // HTML in new code is text.
        let left_out = match format {
            CODE if !state.is_on => &[MARKS[CODE], "Html"][..],
            _ => &MARKS[format..=format],
        };
        both_with_plain_formulas([&after, text])
            .map_or(Ok(()), |[after, text]| reads_as(&after, &text, left_out))
    }

    /// Checks what a block shows, after the format was taken off if `is_on` is set.
    fn check_looks(&self, old: &Reading<'_>, new: &[Look], is_on: bool) -> Result<(), String> {
        let was = looks(old);
        if was.len() != new.len() {
            return Err("other text".to_owned());
        }
        for ((was, is), shown) in was.iter().zip(new).zip(&old.shown) {
            if was.0 != is.0 {
                return Err("other text".to_owned());
            }
            if matches!(was.0.as_str(), "" | " " | "\n" | IMAGE) {
                continue;
            }
            for kind in (0..5).filter(|kind| *kind != self.format) {
                if was.1[kind] != is.1[kind] {
                    return Err("another format changed".to_owned());
                }
            }
            let (had, has) = (was.1[self.format], is.1[self.format]);
            let is_selected = (shown.range.start as u32) < self.range.end
                && self.range.start < shown.range.end as u32;
            if had && !has && !is_on {
                return Err("the command that gives the format takes it".to_owned());
            }
            if has && !had && (is_on || !(is_selected || self.range.is_empty())) {
                return Err("text gets the format that should not".to_owned());
            }
        }
        Ok(())
    }
}

fn check(text: &str, range: (usize, usize), format: usize) -> Result<(), String> {
    let split = split(text);
    let (start, end) = (place(text, range.0), place(text, range.1));
    let range = ByteRange::new(start.min(end), start.max(end));
    let case = Case {
        text,
        split: &split,
        range,
        format,
    };
    case.check()
}

/// Formats text without any format and takes it off again.
fn check_undo(text: &str, range: ByteRange, format: usize) -> Result<(), String> {
    // Code in the selection becomes one with the code around it.
    if format == CODE && text.contains('`') {
        return Ok(());
    }
    let format = FORMATS[format];
    let Some(shifted) = set_format(text, &split(text), range, format) else {
        return Ok(());
    };
    let there = shifted.edited.made.apply(text).ok_or("it does not fit")?;
    let back = set_format(&there, &split(&there), shifted.range, format);
    let back = back.ok_or_else(|| format!("no way back: {text:?} {there:?}"))?;
    let after = back.edited.made.apply(&there).ok_or("it does not fit")?;
    if after != text {
        return Err(format!("not undone: {text:?} {there:?} {after:?}"));
    }
    Ok(())
}

/// Switches a format at a caret and types two letters, which get it and leave the rest as it was.
fn check_typing(text: &str, at: usize, format: usize) -> Result<(), String> {
    let before = split(text);
    let words: Vec<usize> = (0..before.pieces.len())
        .filter(|&piece| is_words(&before.pieces[piece]))
        .collect();
    let Some(&piece) = words.get(at % words.len().max(1)) else {
        return Ok(());
    };
    let old = read(text, &before.pieces[piece], &before.definitions);
    let count = at / words.len() % (old.shown.len() + 1);
    let content = before.pieces[piece].content.start;
    let last = count
        .checked_sub(1)
        .map(|last| old.shown[last].range.end as u32);
    let mut caret = last.unwrap_or(content);
    let mut wanted = looks(&old);
    let mut after = text.to_owned();
    let mut kept = Kept::default();
    for (index, letter) in ["x", "y"].into_iter().enumerate() {
        let split = split(&after);
        let spot = Spot {
            text: &after,
            ending: dominant(&after),
            split: &split,
            piece,
        };
        if index == 0 {
            let formats = formats_at(spot, caret, &kept);
            // A part of inline code cannot have another format.
            if formats.has(Format::Code) && format != CODE {
                return Ok(());
            }
            let switched = formats.switched(FORMATS[format], &after, &split, caret);
            if switched.has(FORMATS[format]) == formats.has(FORMATS[format]) {
                return Err("it is not switched".to_owned());
            }
            kept.formats = Some(switched);
        }
        let formats = kept.formats.unwrap_or_default();
        let marks = FORMATS.map(|format| formats.has(format));
        let place = ByteRange::new(caret, caret);
        let edited = insert(spot, place, letter, &kept).ok_or("a letter is not written")?;
        after = edited.made.apply(&after).ok_or("it does not fit")?;
        caret = edited.caret;
        kept = edited.kept;
        wanted.insert(
            count + index,
            (
                letter.to_owned(),
                [marks[0], marks[1], marks[2], marks[3], false],
            ),
        );
    }
    let split = split(&after);
    let new = looks(&read(&after, &split.pieces[piece], &split.definitions));
    let fail = |what: &str| {
        let format = FORMATS[format];
        Err(format!(
            "{format:?} at {count}, {what}:\n{text:?}\n{after:?}"
        ))
    };
    let letters =
        |looks: &[Look]| -> String { looks.iter().map(|(text, _)| text.as_str()).collect() };
    if letters(&new) != letters(&wanted) {
        return fail("other text");
    }
    for (index, (is, want)) in new.iter().zip(&wanted).enumerate() {
        let is_new = index == count || index == count + 1;
        if is_new && is.1[..=CODE] != want.1[..=CODE] {
            return fail("the letters have another format");
        }
        if !is_new && !is.0.trim().is_empty() && is.1 != want.1 {
            return fail("another format changed");
        }
    }
    Ok(())
}

#[test]
fn only_the_format_of_selected_text_changes_in_the_fixtures() {
    for (name, text) in files() {
        for step in 0..24 {
            let start = text.len() / 24 * step;
            let result = check(&text, (start, start + 40 * step), step % 4);
            assert!(result.is_ok(), "{name}: {}", result.unwrap_err());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn letters_typed_next_get_the_switched_format(
        words in prop::collection::vec(prop::sample::select(SIMPLE.to_vec()), 1..5),
        at in 0usize..60,
        format in 0usize..4,
    ) {
        check_typing(&words.join(" "), at, format).map_err(TestCaseError::fail)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    fn only_the_format_of_selected_text_changes(
        text in words(),
        range in (0usize..100, 0usize..100),
        format in 0usize..4,
    ) {
        check(&text, range, format).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn only_the_format_of_selected_text_changes_in_nested_documents(
        text in nested(),
        range in (0usize..200, 0usize..200),
        format in 0usize..4,
    ) {
        check(&text, range, format).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn only_the_format_of_selected_text_changes_beside_every_block(
        doc in beside(paragraph()),
        range in (0usize..100, 0usize..100),
        format in 0usize..4,
    ) {
        // Known issue 140: without its marks, text in quotes right below a definition is the title of that.
        let is_below = doc.above.kind == Kind::Definition && !doc.above.is_apart;
        prop_assume!(!is_below || !doc.text.contains('"'));
        let (start, length) = (doc.block.start as usize, doc.block.len() as usize + 1);
        let range = (start + range.0 % length, start + range.1 % length);
        check(&doc.text, range, format).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn a_format_that_is_taken_off_again_leaves_no_trace(
        words in prop::collection::vec(prop::sample::select(vec!["a", "b.", "\"c\"", "[d](u)", "`e`", "é"]), 1..6),
        picked in (0usize..6, 0usize..6),
        format in 0usize..4,
    ) {
        let text = words.join(" ");
        let (first, last) = (picked.0.min(picked.1), picked.0.max(picked.1));
        let start: usize = words.iter().take(first).map(|word| word.len() + 1).sum();
        let end: usize = words.iter().take(last + 1).map(|word| word.len() + 1).sum();
        let range = ByteRange::new(start.min(text.len()) as u32, (end - 1).min(text.len()) as u32);
        check_undo(&text, range, format).map_err(TestCaseError::fail)?;
    }
}
