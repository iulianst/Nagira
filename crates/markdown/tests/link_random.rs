//! The command that makes links, on random ranges of random documents.

#[path = "common/checks.rs"]
mod checks;
mod common;
#[path = "common/events.rs"]
mod events;
#[path = "common/math.rs"]
mod math;
#[path = "common/words.rs"]
mod words;

use checks::{no_new_breaks, same_blocks_but};
use common::blocks::beside;
use common::{files, nested};
use events::reads_as;
use math::both_with_plain_formulas;
use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{Shifted, link_at, read, set_link};
use nagira_markdown::{InlineKind, Split, inlines, split};
use proptest::prelude::*;
use words::{Look, is_words, looks, paragraph, place, same_source, words};

/// Where a link is in what [`looks`] gives.
const LINK: usize = 4;

const ADDRESSES: [&str; 6] = ["", "v", "a b", "(", "\\_", "https://a.b/?c&amp;d"];

/// The texts for the link. `None` leaves the one that it has.
const LABELS: [Option<&str>; 5] = [None, None, Some("new"), Some("x *y"), Some("")];

fn set(
    text: &str,
    split: &Split,
    range: ByteRange,
    label: Option<&str>,
    to: &str,
) -> Option<Shifted> {
    let old = link_at(text, split, range)?;
    let label = label.unwrap_or(&old.text);
    set_link(text, dominant(text), split, range, label, to)
}

fn is_in_formula(text: &str, split: &Split, at: u32) -> bool {
    let inlines = |piece| inlines(text, piece, &split.definitions);
    let mut inlines = split.pieces.iter().flat_map(inlines);
    inlines.any(|inline| {
        let is_formula = matches!(inline.kind, InlineKind::Math { .. });
        is_formula && inline.range.start < at && at < inline.range.end
    })
}

fn check(text: &str, range: (usize, usize), label: usize, to: usize) -> Result<(), String> {
    let before = split(text);
    let (start, end) = (place(text, range.0), place(text, range.1));
    let range = ByteRange::new(start.min(end), start.max(end));
    let (label, to) = (LABELS[label], ADDRESSES[to]);
    // The caret is never within the source of a formula.
    if is_in_formula(text, &before, start) || is_in_formula(text, &before, end) {
        return Ok(());
    }
    let is_put_in = link_at(text, &before, range).is_some_and(|parts| parts.text.is_empty());
    let Some(shifted) = set(text, &before, range, label, to) else {
        return Ok(());
    };
    let after = shifted.edited.made.apply(text).ok_or("it does not fit")?;
    let fail = |what: &str| {
        Err(format!(
            "{range:?} {label:?} {to:?} {what}:\n{text:?}\n{after:?}"
        ))
    };
    if after == text {
        return fail("nothing changes");
    }
    let split = split(&after);
    // What a link does to the blocks around an empty row is what typing does there.
    if is_put_in {
        return Ok(());
    }
    let link = link_at(&after, &split, shifted.range).ok_or("no text is selected")?;
    // A caret at the end of a text that was a link can be beside another one, which is `link` then.
    let is_another = link.is_link && range.is_empty() && to.is_empty();
    if link.is_link == to.is_empty() && !is_another {
        return fail("it is not as asked for");
    }
    // Nothing in this one is Markdown.
    if link.is_link && !is_another && label == Some("new") && link.text != "new" {
        return fail("another text than asked for");
    }
    if split.pieces.len() != before.pieces.len() || split.definitions != before.definitions {
        return fail("other blocks");
    }
    let mut changed = Vec::new();
    for (index, (was, is)) in before.pieces.iter().zip(&split.pieces).enumerate() {
        let source = &text[was.range.start as usize..was.range.end as usize];
        if source == &after[is.range.start as usize..is.range.end as usize] {
            continue;
        }
        changed.push(index);
        if !is_words(was) {
            continue;
        }
        if (was.kind, &was.levels) != (is.kind, &is.levels) {
            return fail("another kind of block");
        }
        let old_reading = read(text, was, &before.definitions);
        let new_reading = read(&after, is, &split.definitions);
        if label.is_none() {
            let (old, new) = (looks(&old_reading), looks(&new_reading));
            let is_same = |(old, new): (&Look, &Look)| {
                old.0 == new.0 && (old.0.trim().is_empty() || old.1[..LINK] == new.1[..LINK])
            };
            if old.len() != new.len() || !old.iter().zip(&new).all(is_same) {
                return fail("another text or format");
            }
            same_source((text, &old_reading), (&after, &new_reading))
                .or_else(|what| fail(&what))?;
        }
    }
    let [changed] = changed[..] else {
        return fail("another number of blocks changed");
    };
    same_blocks_but(text, &after, changed..changed + 1)?;
    no_new_breaks(text, &after)?;
    match label {
        None => both_with_plain_formulas([&after, text])
            .map_or(Ok(()), |[after, text]| reads_as(&after, &text, &["Link"])),
        Some(_) => Ok(()),
    }
}

/// Makes text without links and other marks a link, and takes it off again.
fn check_undo(words: &[&str], first: usize, last: usize) -> Result<(), String> {
    let text = words.join(" ");
    let (first, last) = (first.min(last) % words.len(), first.max(last) % words.len());
    let (first, last) = (first.min(last), first.max(last));
    let start: usize = words[..first].iter().map(|word| word.len() + 1).sum();
    let end: usize = words[..=last].iter().map(|word| word.len() + 1).sum();
    let range = ByteRange::new(start as u32, end as u32 - 1);
    let made = set(&text, &split(&text), range, None, "u").ok_or("no link is made")?;
    let there = made.edited.made.apply(&text).ok_or("it does not fit")?;
    let back = set(&there, &split(&there), made.range, None, "").ok_or("no way back")?;
    let after = back.edited.made.apply(&there).ok_or("it does not fit")?;
    if after == text {
        Ok(())
    } else {
        Err(format!("not undone: {text:?} {there:?} {after:?}"))
    }
}

#[test]
fn only_the_link_changes_in_the_fixtures() {
    for (name, text) in files() {
        for step in 0..60 {
            let start = text.len() / 60 * step;
            let result = check(&text, (start, start + step % 30), step % 5, step % 6);
            assert!(result.is_ok(), "{name}: {}", result.unwrap_err());
        }
    }
}

/// The caret is at the start of the first link, which becomes the text "new".
#[test]
fn a_link_right_beside_one_that_becomes_text_stays() {
    let text = "[a [$x$]](u)[x y](u)";
    assert_eq!(check(text, (0, 0), 2, 0), Ok(()));
    let set = set(text, &split(text), ByteRange::new(0, 0), Some("new"), "").expect("a change");
    let after = set.edited.made.apply(text);
    assert_eq!(after.as_deref(), Some("new[x y](u)"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    fn only_the_link_changes(
        text in words(),
        range in (0usize..100, 0usize..100),
        label in 0usize..5,
        to in 0usize..6,
    ) {
        check(&text, range, label, to).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn only_the_link_changes_in_nested_documents(
        text in nested(),
        start in 0usize..200,
        length in 0usize..12,
        label in 0usize..5,
        to in 0usize..6,
    ) {
        check(&text, (start, start + length), label, to).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn only_the_link_changes_beside_every_block(
        doc in beside(paragraph()),
        range in (0usize..100, 0usize..100),
        label in 0usize..5,
        to in 0usize..6,
    ) {
        let (start, length) = (doc.block.start as usize, doc.block.len() as usize + 1);
        let range = (start + range.0 % length, start + range.1 % length);
        check(&doc.text, range, label, to).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn a_link_that_is_taken_off_again_leaves_no_trace(
        words in prop::collection::vec(prop::sample::select(vec!["a", "*b*", "**c d**", "`e`", "\\*", "![f](u)"]), 1..6),
        picked in (0usize..6, 0usize..6),
    ) {
        check_undo(&words, picked.0, picked.1).map_err(TestCaseError::fail)?;
    }
}
