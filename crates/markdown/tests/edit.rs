//! Typing and deleting beside hidden marks leaves the right characters, and keeps their format.

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{Edited, Kept, Reading, Shown, Spot, delete, insert, read};
use nagira_markdown::split;
use proptest::prelude::*;

const WORDS: [&str; 22] = [
    "*x*",
    "**x y**",
    "_x_",
    "__x y__",
    "~~x y~~",
    "`x`",
    "`xy`",
    "[x y](u)",
    "***x y***",
    "**a *b***",
    "*a **b** c*",
    "[**x** y](u)",
    "**[x](u)**",
    "**`x`** b",
    "**x.**",
    "*\"x\"*",
    "**a, b**",
    "\\*",
    "&amp;",
    "[*x*](u)",
    "**a [b c](u)**",
    "![d](u)",
];
const GAPS: [&str; 10] = [" ", " ", " ", "a", " b ", ",", ". ", "\n", "(", "\n"];
const PREFIXES: [(&str, &str); 5] = [
    ("", ""),
    ("# ", ""),
    ("> ", "> "),
    ("- ", "  "),
    ("> 1. ", ">    "),
];

/// A paragraph or heading of formatted words, in a container or not.
fn paragraph() -> impl Strategy<Value = String> {
    let word = prop::sample::select(WORDS.to_vec());
    let gap = prop::sample::select(GAPS.to_vec());
    let start = prop::sample::select(vec!["", "", "a", "a ", "("]);
    let end = prop::sample::select(vec!["", "c"]);
    let prefix = prop::sample::select(PREFIXES.to_vec());
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    let words = prop::collection::vec((word, gap), 1..4);
    (start, words, end, prefix, ending).prop_map(|(start, words, end, prefix, ending)| {
        let words: String = words.iter().flat_map(|(word, gap)| [*word, *gap]).collect();
        let text = format!("{start}{words}{end}");
        let (first, rest) = prefix;
        // A heading has one line.
        let between = if first == "# " {
            " ".to_owned()
        } else {
            format!("{ending}{rest}")
        };
        format!("{first}{}", text.trim().replace('\n', &between))
    })
}

/// A character that shows, with its marks: bold, italic, struck, code and link.
type Character = (String, [Option<String>; 5]);

const NO_MARKS: [Option<String>; 5] = [const { None }; 5];

fn characters(text: &str, reading: &Reading<'_>) -> Vec<Character> {
    let mark = |marks: usize| text[reading.marks[marks].open.clone()].to_owned();
    let character = |shown: &Shown<'_>| {
        let [strong, emphasis, struck] = shown.formats;
        let marks = [strong, emphasis, struck, shown.code, shown.link];
        (
            shown.text.clone().into_owned(),
            marks.map(|marks| marks.map(mark)),
        )
    };
    reading.shown.iter().map(character).collect()
}

/// The marks of each character that is no space.
fn marks(characters: &[Character]) -> impl Iterator<Item = &[Option<String>; 5]> {
    let letters = characters
        .iter()
        .filter(|(text, _)| !text.trim().is_empty());
    letters.map(|(_, marks)| marks)
}

/// Reads the only piece of `text`.
fn with_reading<T>(text: &str, then: impl FnOnce(&Reading<'_>) -> T) -> Option<T> {
    let split = split(text);
    let [piece] = split.pieces.as_slice() else {
        return None;
    };
    Some(then(&read(text, piece, &split.definitions)))
}

/// `characters` without the spaces that have no neighbour in their line.
fn settled(characters: &[Character]) -> String {
    let text: String = characters.iter().map(|(text, _)| text.as_str()).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Edit<'a> {
    text: &'a str,
    kept: Kept,
}

impl Edit<'_> {
    fn insert(&self, range: ByteRange, new: &str) -> Option<Edited> {
        self.with_spot(|spot| insert(spot, range, new, &self.kept))
    }

    fn delete(&self, range: ByteRange) -> Edited {
        self.with_spot(|spot| delete(spot, range, &self.kept))
    }

    fn with_spot<T>(&self, then: impl FnOnce(Spot<'_>) -> T) -> T {
        then(Spot {
            text: self.text,
            ending: dominant(self.text),
            split: &split(self.text),
            piece: 0,
        })
    }
}

/// Makes `edited` and checks that it shows `wanted`. Returns the text after it.
fn check(text: &str, edited: &Edited, wanted: &[Character], name: &str) -> Result<String, String> {
    let after = edited.made.apply(text).ok_or("the range does not fit")?;
    let problem = |what: &str| Err(format!("{name}: {what}: {text:?} -> {after:?}"));
    let Some(shown) = with_reading(&after, |reading| characters(&after, reading)) else {
        return problem("another number of pieces");
    };
    if settled(&shown) != settled(wanted) {
        return problem("other characters");
    }
    for (was, is) in marks(wanted).zip(marks(&shown)) {
        for (was, is) in was.iter().zip(is) {
            match (was, is) {
                (Some(was), Some(is)) if was != is => return problem("another mark"),
                (Some(_), None) if name.starts_with("type") => return problem("a format gone"),
                _ => {}
            }
        }
    }
    let is_backslash = name.starts_with("backslash");
    if !is_backslash && after.matches('\\').count() > text.matches('\\').count() {
        return problem("a new backslash");
    }
    Ok(after)
}

/// Marks that close and open again around a space.
fn restarts(text: &str) -> usize {
    let pairs = ["** **", "__ __", "~~ ~~", "* *", "_ _"];
    pairs.iter().map(|pair| text.matches(pair).count()).sum()
}

/// Types a space after formatted text, and then a letter.
fn check_space(text: &str, reading: &Reading<'_>, at: usize) -> Result<(), String> {
    let (Some(before), after) = (reading.shown.get(at), reading.shown.get(at + 1)) else {
        return Ok(());
    };
    let is_plain = before.code.is_none() && before.link.is_none();
    let ends = after.is_none_or(|after| after.formats.iter().all(Option::is_none));
    let formatted = before.formats.iter().any(Option::is_some) && before.text != " ";
    if !(is_plain && ends && formatted) {
        return Ok(());
    }
    let place = ByteRange::new(before.range.end as u32, before.range.end as u32);
    let first = Edit {
        text,
        kept: Kept::default(),
    };
    let Some(space) = first.insert(place, " ") else {
        return Ok(());
    };
    let spaced = space.made.apply(text).ok_or("the range does not fit")?;
    let place = ByteRange::new(space.caret, space.caret);
    let second = Edit {
        text: &spaced,
        kept: space.kept,
    };
    let letter = second
        .insert(place, "x")
        .ok_or("the letter was not written")?;
    let after = letter.made.apply(&spaced).ok_or("the range does not fit")?;
    let mut wanted = characters(text, reading);
    let marks = wanted[at].1.clone();
    wanted.insert(at + 1, (" ".to_owned(), NO_MARKS));
    wanted.insert(at + 2, ("x".to_owned(), marks));
    check(&spaced, &letter, &wanted, "kept")?;
    if restarts(&after) > restarts(text) {
        return Err(format!("marks start again: {text:?} -> {after:?}"));
    }
    Ok(())
}

/// Types a `\` and a letter or sign, which show in this order. Then deletes the `\` again.
fn check_backslash(
    edit: &Edit<'_>,
    characters: &[Character],
    at: usize,
    start: usize,
) -> Result<(), String> {
    let place = ByteRange::new(start as u32, start as u32);
    let first = edit.insert(place, "\\").ok_or("no backslash")?;
    let mut wanted = characters.to_vec();
    wanted.insert(at, ("\\".to_owned(), NO_MARKS));
    let text = check(edit.text, &first, &wanted, &format!("backslash at {at}"))?;
    let second = Edit {
        text: &text,
        kept: first.kept.clone(),
    };
    let place = ByteRange::new(first.caret, first.caret);
    let letter = second.insert(place, "x").ok_or("no letter")?;
    wanted.insert(at + 1, ("x".to_owned(), NO_MARKS));
    check(&text, &letter, &wanted, &format!("backslash and x at {at}"))?;
    let written = with_reading(&text, |reading| {
        let is_it = |shown: &&Shown<'_>| shown.range.end == first.caret as usize;
        reading
            .shown
            .iter()
            .find(is_it)
            .map(|shown| shown.range.clone())
    });
    let Some(Some(range)) = written else {
        return Err(format!(
            "the caret is wrong: {:?} -> {text:?} {first:?}",
            edit.text
        ));
    };
    let gone = second.delete(ByteRange::new(range.start as u32, range.end as u32));
    check(&text, &gone, characters, &format!("backslash gone at {at}"))?;
    Ok(())
}

/// Deletes and replaces one to five characters from the one at `at`.
fn check_removals(
    edit: &Edit<'_>,
    reading: &Reading<'_>,
    characters: &[Character],
    at: usize,
) -> Result<(), String> {
    let shown = &reading.shown;
    for end in at + 1..=(at + 5).min(shown.len()) {
        let range = ByteRange::new(
            shown[at].range.start as u32,
            shown[end - 1].range.end as u32,
        );
        let mut wanted = characters.to_vec();
        wanted.splice(at..end, [("x".to_owned(), NO_MARKS)]);
        let edited = edit
            .insert(range, "x")
            .ok_or("the letter was not written")?;
        check(edit.text, &edited, &wanted, &format!("replace {at}..{end}"))?;
        wanted.remove(at);
        if settled(&wanted).is_empty() {
            continue;
        }
        check(
            edit.text,
            &edit.delete(range),
            &wanted,
            &format!("delete {at}..{end}"),
        )?;
    }
    Ok(())
}

fn check_all(text: &str) -> Result<(), String> {
    let check_reading = |reading: &Reading<'_>| {
        let shown = &reading.shown;
        let characters = characters(text, reading);
        // Marks that show are text that an edit may make into marks again.
        let is_mark = |shown: &Shown<'_>| {
            shown.range.len() == 1
                && shown
                    .text
                    .contains(['*', '_', '~', '`', '[', ']', '!', '\\'])
        };
        if shown.iter().any(is_mark) {
            return Ok(());
        }
        let edit = Edit {
            text,
            kept: Kept::default(),
        };
        for at in 0..=shown.len() {
            let start = match at.checked_sub(1) {
                Some(before) => shown[before].range.end,
                None => shown[0].range.start,
            };
            for new in ["x", " ", "."] {
                let place = ByteRange::new(start as u32, start as u32);
                let Some(edited) = edit.insert(place, new) else {
                    continue;
                };
                let mut wanted = characters.clone();
                wanted.insert(at, (new.to_owned(), NO_MARKS));
                let after = check(text, &edited, &wanted, &format!("type {new:?} at {at}"))?;
                if !after[..edited.caret as usize].ends_with(new) {
                    return Err(format!(
                        "the caret is wrong: {text:?} -> {after:?} {edited:?}"
                    ));
                }
            }
            check_backslash(&edit, &characters, at, start)?;
            check_removals(&edit, reading, &characters, at)?;
            check_space(text, reading, at)?;
        }
        Ok(())
    };
    with_reading(text, check_reading).unwrap_or(Ok(()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn edits_beside_marks_show_the_right_characters(text in paragraph()) {
        prop_assert_eq!(check_all(&text), Ok(()));
    }
}
