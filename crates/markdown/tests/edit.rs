//! Typing and deleting beside hidden marks leaves the right characters, and keeps their format.

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::PieceKind;
use nagira_markdown::edit::{
    Edited, IMAGE, Kept, MarkKind, Marks, Reading, Shown, Spot, delete, insert, insert_on_row,
    insert_typed, read,
};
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

    fn type_text(&self, range: ByteRange, new: &str) -> Option<Edited> {
        let typed = self.kept.backslashes.clone();
        insert_typed(self.text, &split(self.text), range, new, &typed, |new| {
            self.insert(range, new)
        })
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
    let first = edit.type_text(place, "\\").ok_or("no backslash")?;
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

/// The places that [`check_typed`] types in. The caret is at the `|`.
const PLACES: [&str; 14] = [
    "a|",
    "a|b",
    "a | b",
    "a|\nb",
    "|a",
    "**a|b** c",
    "**a|**",
    "[a|b](.)",
    "- a|\n- b",
    "- |\n- b",
    "> 1. a|\n>    b",
    "# a|\n\nb",
    "a|\n===",
    "a\n\n|b\n\nc",
];
const KEYS: [&str; 25] = [
    "\\", "\\", "\\", "\\", "\\", "w", "y", " ", ".", "*", "_", "~", "[", "]", "(", ")", "#", "-",
    "+", ">", "&", ";", "!", "{", "|",
];

/// Types `keys` one by one. All letters and backslashes are seen, in the order they were typed, and all signs that are seen
/// were typed there. A sign that makes marks, such as the second `*` of `\*a*`, is not seen, as behind any other text.
/// What is in a link's address or shows as source is left out: there it depends on what the text has become.
fn check_typed(place: &str, keys: &[&str]) -> Result<(), String> {
    let caret = place.find('|').ok_or("no caret")?;
    let mut text = place.replacen('|', "", 1);
    let ending = dominant(&text);
    let (mut caret, mut kept) = (caret as u32, Kept::default());
    let seen = |text: &str| -> Option<Vec<String>> {
        let split = split(text);
        let mut all = Vec::new();
        for piece in &split.pieces {
            let reading = read(text, piece, &split.definitions);
            let is_marks = |marks: &Marks| {
                marks.kind == MarkKind::Link && &text[marks.close.clone()] != "](.)"
            };
            let is_image = |shown: &Shown<'_>| shown.text == IMAGE;
            if reading.marks.iter().any(is_marks)
                || reading.shown.iter().any(is_image)
                || !reading.html.is_empty()
                || !matches!(
                    piece.kind,
                    PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty
                )
            {
                return None;
            }
            all.extend(reading.shown.iter().map(|shown| shown.text.to_string()));
        }
        Some(all)
    };
    let is_word = |text: &&String| {
        let mut characters = text.chars();
        characters.all(|c| c.is_alphanumeric() || c == '\\')
    };
    let before = seen(&text).ok_or("the place shows no text")?;
    let words = |all: &[String]| all.iter().filter(is_word).cloned().collect::<String>();
    // How much of it is behind the caret.
    let behind = {
        let split = split(&text);
        let mut after = 0;
        for piece in &split.pieces {
            let reading = read(&text, piece, &split.definitions);
            let shown = reading.shown.iter();
            after += shown
                .filter(|shown| shown.range.start >= caret as usize)
                .filter(|shown| is_word(&&shown.text.to_string()))
                .count();
        }
        after
    };
    let old = words(&before);
    let (start, end) = old.split_at(old.len() - behind);
    let mut typed = String::new();
    for key in keys {
        let pieces = split(&text);
        let backslashes = kept.backslashes.clone();
        let at = ByteRange::new(caret, caret);
        let edited = insert_typed(
            &text,
            &pieces,
            at,
            key,
            &backslashes,
            |new| match Spot::find(&text, ending, &pieces, caret) {
                Some(spot) => insert(spot, at, new, &kept),
                None => insert_on_row(&text, ending, &pieces, caret, new, &kept),
            },
        );
        let Some(edited) = edited else {
            continue;
        };
        let was = text.clone();
        text = edited.made.apply(&text).ok_or("the range does not fit")?;
        (caret, kept) = (edited.caret, edited.kept);
        typed.push_str(key);
        let Some(all) = seen(&text) else {
            return Ok(());
        };
        let new: String = typed.chars().filter(|c| is_word(&&c.to_string())).collect();
        if words(&all) != [start, &new, end].concat() {
            return Err(format!("{place:?}, {typed:?}: {was:?} -> {text:?}"));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn typed_backslashes_are_seen(
        place in prop::sample::select(PLACES.to_vec()),
        ending in prop::sample::select(vec!["\n", "\r\n", "\r"]),
        keys in prop::collection::vec(prop::sample::select(KEYS.to_vec()), 1..10),
    ) {
        prop_assert_eq!(check_typed(&place.replace('\n', ending), &keys), Ok(()));
    }

    #[test]
    fn edits_beside_marks_show_the_right_characters(text in paragraph()) {
        prop_assert_eq!(check_all(&text), Ok(()));
    }
}
