//! Headless tests of what the keys delete beside hidden marks: what is seen there.

use nagira_render::{Field, UnitKind};
use proptest::prelude::*;
use rune::{Ime, Key, KeyEvent, KeyPlatform, Mods, Runtime, TextEdit};

use super::backslash_tests::seen;
use crate::State;
use crate::document::undo::Way;
use crate::page::cells::tests::{open, shown, types};
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::pictures::concealed;
use crate::page::tests::{page, text};
use crate::tests::helpers::settle;
use crate::undo::travel;

/// What stands for one character.
const UNITS: [&str; 5] = ["\\\\", "\\*", "&amp;", "&ouml;", "a"];

/// The signs around formatted text.
const MARKS: [(&str, &str); 7] = [
    ("**", "**"),
    ("*", "*"),
    ("~~", "~~"),
    ("`", "`"),
    ("[", "](u)"),
    ("***", "***"),
    ("**~~", "~~**"),
];

/// What is held to delete by words: Option on a Mac, where Command goes to the start of the line, and Control elsewhere.
fn by_words(platform: KeyPlatform) -> Mods {
    let is_mac = platform == KeyPlatform::Mac;
    Mods {
        cmd: !is_mac,
        ctrl: !is_mac,
        alt: is_mac,
        ..Mods::default()
    }
}

/// A key, with what is held and how often it is pressed.
type Press = (Key, Mods, usize);

/// Goes to the seen character `at` of the block with Right, or with Left from its end, then presses `keys` and types `new`. A
/// plain field with the same text shows the same after that.
fn check(source: &str, at: usize, is_from_end: bool, keys: &[Press], new: &str) {
    let mut rt = open(&["¦", source].concat());
    press(&mut rt, Key::Home);
    let all = seen(&rt);
    let mut plain = TextEdit::new(all.as_str());
    let count = all.chars().count();
    let goes = |rt: &mut Runtime<State>, plain: &mut TextEdit, key: &Key, mods, count| {
        for _ in 0..count {
            press_with(rt, key.clone(), mods);
            let key = key.clone();
            plain.key_in_on(&KeyEvent { key, mods }, None, KeyPlatform::current());
        }
    };
    plain.set_caret(0);
    if is_from_end {
        goes(&mut rt, &mut plain, &Key::End, Mods::default(), 1);
        plain.set_caret(all.len());
        goes(&mut rt, &mut plain, &Key::Left, Mods::default(), count - at);
    } else {
        goes(&mut rt, &mut plain, &Key::Right, Mods::default(), at);
    }
    let before = shown(&rt);
    for (key, mods, count) in keys {
        goes(&mut rt, &mut plain, key, *mods, *count);
    }
    types(&mut rt, new);
    if !new.is_empty() {
        plain.insert(new);
    }
    assert_eq!(
        seen(&rt),
        plain.text,
        "{before:?}, {keys:?}: {:?}",
        text(&rt)
    );
}

#[test]
fn delete_behind_an_escaped_backslash_leaves_it() {
    let mut rt = open("p\\\\¦~~s~~t\n");
    press(&mut rt, Key::Delete);
    assert_eq!(shown(&rt), "p\\\\¦t\n");
    let mut rt = open("p\\\\¦~~s~~t\n");
    press_with(&mut rt, Key::Right, shift());
    types(&mut rt, "x");
    assert_eq!(seen(&rt), "p\\xt");
    let mut rt = open("| p\\|¦~~s~~t |\n|---|\n");
    press(&mut rt, Key::Delete);
    assert_eq!(text(&rt), "| p\\|t |\n|---|\n");
}

#[test]
fn the_keys_of_a_mac_take_what_is_seen_too() {
    let control = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for (key, mods, after) in [
        (Key::Text("d".into()), control, "p\\\\¦t\n"),
        (Key::Text("h".into()), control, "p¦~~s~~t\n"),
        (Key::Delete, Mods::default(), "p\\\\¦t\n"),
        (Key::Backspace, Mods::default(), "p¦~~s~~t\n"),
    ] {
        let mut rt = open("p\\\\¦~~s~~t\n");
        rt.set_key_platform(KeyPlatform::Mac);
        press_with(&mut rt, key, mods);
        assert_eq!(shown(&rt), after);
    }
    // What is selected over blocks goes, and not a character beside the caret.
    let mut rt = open("ab¦\n\ncd\n");
    rt.set_key_platform(KeyPlatform::Mac);
    for _ in 0..2 {
        press_with(&mut rt, Key::Right, shift());
    }
    press_with(&mut rt, Key::Text("h".into()), control);
    assert_eq!(shown(&rt), "ab¦d\n");
}

/// The start is that of the text between two line breaks that show. A soft one shows as a space.
#[test]
fn command_and_backspace_on_a_mac_take_the_line_and_not_the_break_before_it() {
    let command = Mods {
        cmd: true,
        ..Mods::default()
    };
    for (before, after) in [
        ("a\\\nbc d¦ e", "a\\\n¦e"),
        ("a\\\r\nbc d¦ e", "a\\\r\n¦e"),
        ("a  \nbc d¦e", "a  \n¦e"),
        ("> a\\\n> bc $x$ d¦e", "> a\\\n> ¦e"),
        ("a\\\nbc ![d](u)¦ e", "a\\\n¦e"),
        ("```\na\nbc¦ d\n```\n", "```\na\n¦ d\n```\n"),
        ("```\r\na\r\nbc¦ d\r\n```\r\n", "```\r\na\r\n¦ d\r\n```\r\n"),
        (
            "> ```\r\n> a\r\n> bc¦\r\n> ```\r\n",
            "> ```\r\n> a\r\n> ¦\r\n> ```\r\n",
        ),
        ("ab ![cde¦f](u) e\n", "¦e\n"),
        ("a\nbc¦ d", "¦d"),
        // At the start of a line, the break before it goes.
        ("a\\\n¦bc", "a¦bc"),
        ("```\r\na\r\n¦bc\r\n```\r\n", "```\r\na¦bc\r\n```\r\n"),
    ] {
        let mut rt = open(before);
        rt.set_key_platform(KeyPlatform::Mac);
        press_with(&mut rt, Key::Backspace, command);
        assert_eq!(shown(&rt), after, "{before:?}");
        rt.update(|s, tx| travel(s, tx, Way::Undo, 1));
        assert_eq!(text(&rt), before.replace('¦', ""));
    }
}

#[test]
fn backspace_takes_a_space_that_was_typed_before_a_line_break() {
    for before in [
        "one¦\ntwo\n",
        "one¦\r\ntwo\r\n",
        "- one¦\n  two\n",
        "> one¦\n> two\n",
        "- > one¦\r\n  > two\r\n",
        "**one¦**\ntwo\n",
        "**one¦\ntwo**\n",
        "`one¦\ntwo`\n",
        "a &amp;¦\ntwo\n",
        "a \\*¦\ntwo\n",
        "one¦\\\ntwo\n",
        "one¦  \ntwo\n",
        "one¦     \ntwo\n",
        "one¦\n",
        "# one¦\n",
        "| one¦ |\n|---|\n",
    ] {
        for typed in [" ", "\t", "  ", "   ", " \t", "\t "] {
            let mut rt = open(before);
            for character in typed.chars() {
                let above = text(&rt).to_owned();
                types(&mut rt, &character.to_string());
                // A second space would make a hard break, and is not written.
                if text(&rt) == above {
                    continue;
                }
                let with_it = shown(&rt);
                press(&mut rt, Key::Backspace);
                assert_eq!(text(&rt), above, "{before:?}, {typed:?}");
                types(&mut rt, &character.to_string());
                assert_eq!(shown(&rt), with_it, "{before:?}, {typed:?}");
            }
            for _ in 0..typed.len() {
                if text(&rt) != before.replace('¦', "") {
                    press(&mut rt, Key::Backspace);
                }
            }
            assert_eq!(text(&rt), before.replace('¦', ""), "{typed:?}");
        }
    }
}

#[test]
fn backspace_takes_each_space_that_was_typed() {
    for before in ["one¦\ntwo\n", "**one¦**\r\ntwo\r\n", "> one¦  \n> two\n"] {
        for typed in [" x ", " x y ", " \\ x ", "y * "] {
            for is_whole in [false, true] {
                let mut rt = open(before);
                if is_whole {
                    rt.ime(Ime::Commit(typed.into()));
                    settle(&mut rt);
                } else {
                    types(&mut rt, typed);
                }
                for _ in typed.chars() {
                    press(&mut rt, Key::Backspace);
                }
                assert_eq!(text(&rt), before.replace('¦', ""), "{typed:?}");
            }
        }
    }
}

#[test]
fn backspace_goes_past_an_unseen_space_of_the_file() {
    for (before, after) in [
        ("one¦ \ntwo\n", "on¦ \ntwo\n"),
        ("one ¦\ntwo\n", "on¦ \ntwo\n"),
        ("> one ¦\r\n> two\r\n", "> on¦ \r\n> two\r\n"),
        ("one¦    \ntwo\n", "on¦    \ntwo\n"),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), after);
    }
    // One typed in another line does not count, and one that is not written neither.
    let mut rt = open("a¦\nbc \nd\n");
    types(&mut rt, " ");
    for _ in 0..3 {
        press(&mut rt, Key::Right);
    }
    types(&mut rt, " ");
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "a \nb¦ \nd\n");
}

#[test]
fn delete_inside_the_marks_of_a_hard_break_takes_the_break() {
    let backspace = Key::Backspace;
    let space = Key::Text(" ".into());
    for (before, key, after) in [
        ("foo¦ \nbar\n", &space, "foo¦bar\n"),
        ("foo x¦ \nbar\n", &backspace, "foo¦bar\n"),
        ("a\\x¦\nbcd\n", &backspace, "a¦bcd\n"),
        ("> foo¦ \n> bar\n", &space, "> foo¦bar\n"),
        ("- a\\x¦\n  bcd\n", &backspace, "- a¦bcd\n"),
        ("a\\x¦\nb", &backspace, "a¦b"),
        ("foo¦ \n**bar** c\n", &space, "foo¦**bar** c\n"),
        ("a\\x¦\n**bcd** e\n", &backspace, "a¦**bcd** e\n"),
        ("a\\x¦\n[b](u) e\n", &backspace, "a¦[b](u) e\n"),
        ("> a\\x¦\n> `bcd` e\n", &backspace, "> a¦`bcd` e\n"),
    ] {
        for line_end in ["\n", "\r\n"] {
            let (before, after) = (
                before.replace('\n', line_end),
                after.replace('\n', line_end),
            );
            let mut rt = open(&before);
            press(&mut rt, key.clone());
            press(&mut rt, Key::Delete);
            assert_eq!(shown(&rt), after, "{before:?}");
            rt.update(|s, tx| travel(s, tx, Way::Undo, 2));
            assert_eq!(text(&rt), before.replace('¦', ""));
        }
    }
}

#[test]
fn delete_by_words_inside_the_marks_of_a_hard_break_takes_the_break() {
    // A Mac leaves the space behind the word.
    for (platform, after) in [
        (KeyPlatform::Windows, "foo¦c\n"),
        (KeyPlatform::Mac, "foo¦ c\n"),
    ] {
        let mut rt = open("foo\\¦\nbar c\n");
        rt.set_key_platform(platform);
        press_with(&mut rt, Key::Delete, by_words(platform));
        assert_eq!(shown(&rt), after, "{platform:?}");
    }
}

#[test]
fn delete_before_a_space_at_the_end_of_a_line_takes_no_letter_for_it() {
    for (before, first, second) in [
        ("on¦e \ntwo\n", "on¦ \ntwo\n", "on¦\ntwo\n"),
        ("one¦ \ntwo\n", "one¦\ntwo\n", "one¦two\n"),
        (
            "- one¦ \r\n  two\r\n",
            "- one¦\r\n  two\r\n",
            "- one¦two\r\n",
        ),
        ("> one¦ \n> two\n", "> one¦\n> two\n", "> one¦two\n"),
        ("one¦\t\ntwo\n", "one¦\ntwo\n", "one¦two\n"),
        // The spaces of a hard break go with it.
        ("one¦  \ntwo\n", "one¦two\n", "one¦wo\n"),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Delete);
        assert_eq!(shown(&rt), first);
        press(&mut rt, Key::Delete);
        assert_eq!(shown(&rt), second);
    }
    for platform in [KeyPlatform::Windows, KeyPlatform::Mac] {
        let mut rt = open("a one ¦\ntwo\n");
        rt.set_key_platform(platform);
        press_with(&mut rt, Key::Backspace, by_words(platform));
        assert_eq!(text(&rt), "a \ntwo\n", "{platform:?}");
    }
}

#[test]
fn backspace_on_an_empty_line_of_code_in_a_block_takes_the_line() {
    for (before, after) in [
        ("- ```\n  a\n  ¦\n  b\n  ```\n", "- ```\n  a¦\n  b\n  ```\n"),
        (
            "- ```\r\n  a\r\n  ¦\r\n  b\r\n  ```\r\n",
            "- ```\r\n  a¦\r\n  b\r\n  ```\r\n",
        ),
        ("> ```\n> a\n> ¦\n> b\n> ```\n", "> ```\n> a¦\n> b\n> ```\n"),
        ("    a\n    ¦\n    b\n", "    a¦\n    b\n"),
    ] {
        let mut rt = open(before);
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), after);
    }
}

#[test]
fn a_key_with_the_caret_inside_an_image_takes_only_the_image() {
    let image = "![some text](u)";
    for (before, after) in [
        ("ab ", " cd\n"),
        ("", " cd\n"),
        ("ab ", "\n"),
        ("> **ab ", " cd**\r\n> e\r\n"),
    ] {
        let whole = [before, image, after].concat();
        for at in 1..image.len() {
            let marked = [before, &image[..at], "¦", &image[at..], after].concat();
            // Rune draws the caret at the nearer end.
            let key = if at < image.len() - at {
                Key::Delete
            } else {
                Key::Backspace
            };
            let platforms = [KeyPlatform::Windows, KeyPlatform::Mac];
            let ways = platforms.map(|platform| (platform, by_words(platform)));
            for (platform, mods) in ways
                .into_iter()
                .chain([(KeyPlatform::current(), Mods::default())])
            {
                let mut rt = open(&marked);
                rt.set_key_platform(platform);
                press_with(&mut rt, key.clone(), mods);
                let has_letters = |part: &str| {
                    let part = part.trim_matches(['>', '*', ' ', '\r', '\n']);
                    text(&rt).contains(part)
                };
                assert!(!text(&rt).contains(image), "{marked:?}");
                if mods == Mods::default() && !before.is_empty() && after != "\n" {
                    assert_eq!(text(&rt), [before, after].concat(), "{marked:?}");
                }
                assert!(
                    has_letters(before) && has_letters(after),
                    "{marked:?}: {}",
                    text(&rt)
                );
                rt.update(|s, tx| travel(s, tx, Way::Undo, 1));
                assert_eq!(text(&rt), whole);
            }
        }
    }
}

/// How many characters are seen in `range` of `field`. An image is one.
fn count_seen(field: &Field, range: std::ops::Range<u32>) -> usize {
    let images = field
        .units
        .iter()
        .filter(|unit| matches!(unit.kind, UnitKind::Image { .. }));
    let images: Vec<_> = images.map(|unit| unit.range).collect();
    let hidden = concealed(field);
    let is_seen = |at: u32| !images.iter().chain(&hidden).any(|it| it.contains(at));
    let part = &field.text[range.start as usize..range.end as usize];
    let signs = part.char_indices().map(|(at, _)| range.start + at as u32);
    let in_part = images.iter().filter(|it| range.contains(&it.start));
    signs.filter(|at| is_seen(*at)).count() + in_part.count()
}

/// What a page can have a caret in.
const PLACES: [&str; 22] = [
    "ab",
    "c d",
    " ",
    "é",
    "\\*",
    "\\\\",
    "\\",
    "&amp;",
    "![a b](u)",
    "![](u \"t\")",
    "[l **k**](u)",
    "[&ouml;](<a b> \"t\")",
    "`x`",
    "`x &amp;\\y`",
    "**m**",
    "*~~n~~*",
    "***\\****",
    "¶",
    " ¶",
    "  ¶",
    "   ¶",
    "\\¶",
];

/// Blocks around these: what is before the first line and before each other, and what is after the last.
const BLOCKS: [(&str, &str, &str); 9] = [
    ("", "", "\n"),
    ("", "  ", ""),
    ("# ", "\n", "\n"),
    ("> ", "> ", "\n\na\n"),
    ("- a\n- ", "  ", "\n"),
    ("> 1. [ ] ", ">    ", "\n"),
    ("| ", "\n", " | b |\n|---|---|\n"),
    ("```\n", "", "\n```\n"),
    ("- ```\n  ", "  ", "\n  ```\n"),
];

/// The ways to delete, or to type over, what is on one side of the caret.
fn ways() -> Vec<(Vec<Press>, &'static str)> {
    let plain = Mods::default();
    let mut ways = vec![(vec![(Key::Backspace, shift(), 1)], "")];
    for (key, arrow) in [(Key::Backspace, Key::Left), (Key::Delete, Key::Right)] {
        for mods in [plain, by_words(KeyPlatform::current())] {
            ways.push((vec![(key.clone(), mods, 1)], ""));
            ways.push((vec![(key.clone(), mods, 2)], ""));
        }
        for new in ["x", "\\"] {
            ways.push((vec![(arrow.clone(), shift(), 1)], new));
        }
        ways.push((vec![(arrow.clone(), shift(), 2), (key, plain, 1)], ""));
    }
    ways
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(80))]

    #[test]
    fn the_keys_take_what_is_seen_beside_escapes_and_marks(
        parts in prop::collection::vec(
            (prop::sample::select(UNITS.to_vec()), prop::sample::select(MARKS.to_vec()), prop::sample::select(UNITS.to_vec())),
            1..4,
        ),
        is_cell in any::<bool>(),
        place in any::<prop::sample::Index>(),
        is_from_end in any::<bool>(),
        way in prop::sample::select(ways()),
    ) {
        let part = |(before, (open, close), inner): &(&str, (&str, &str), &str)| {
            // Code has no escapes.
            let inner = if *open == "`" { "i" } else { inner };
            [before, open, inner, "c", inner, close, before].concat()
        };
        let words: String = parts.iter().map(part).collect();
        let source = if is_cell { format!("| p{words}q |\n|---|\n") } else { format!("p{words}q\n") };
        let length = seen(&open(&["¦", &source].concat())).chars().count();
        let (keys, new) = way;
        // Not all signs beside each other are marks. The keys stay in the block.
        prop_assume!(length == 2 + 5 * parts.len());
        check(&source, 2 + place.index(length - 3), is_from_end, &keys, new);
    }

    /// The invariant of [`Page::seen_beside`], with the caret anywhere in the source, as after a switch from Source Edit.
    #[test]
    fn a_key_takes_only_what_is_right_at_the_caret(
        parts in prop::collection::vec(prop::sample::select(PLACES.to_vec()), 1..8),
        (first, other, last) in prop::sample::select(BLOCKS.to_vec()),
        line_end in prop::sample::select(vec!["\n", "\r\n", "\r"]),
        place in any::<prop::sample::Index>(),
        forward in any::<bool>(),
        is_word in any::<bool>(),
    ) {
        let words = parts.concat().replace('¶', &["\n", other].concat());
        let source = [first, &words, last].concat().replace('\n', line_end);
        let ends: Vec<_> = source.char_indices().map(|(at, _)| at).chain([source.len()]).collect();
        let is_in_line_end = |at: usize| source[..at].ends_with('\r') && source[at..].starts_with('\n');
        let at = ends[place.index(ends.len())];
        prop_assume!(!is_in_line_end(at));
        let mut rt = open(&[&source[..at], "¦", &source[at..]].concat());
        let key = if forward { Key::Delete } else { Key::Backspace };
        let mods = if is_word { by_words(KeyPlatform::current()) } else { Mods::default() };
        let ev = KeyEvent { key: key.clone(), mods };
        if let Some(range) = page(&rt).next_shown(text(&rt), &ev, forward, KeyPlatform::current()) {
            let active = &page(&rt).active;
            let field = &active.field;
            let start = active.origin.place(0).expect("a text of the document");
            let (start, end) = (range.start - start, range.end - start);
            let caret = active.edit.range().1 as u32;
            prop_assert!(start < end && field.text.get(start as usize..end as usize).is_some());
            // Nothing that is seen is between the caret and what goes.
            let near = if forward { start } else { end };
            let is_beside = concealed(field).iter().any(|it| it.start <= caret && caret <= it.end);
            let has_unseen = (start..end).any(|at| concealed(field).iter().any(|it| it.contains(at)));
            prop_assert!(is_beside || has_unseen, "the key is for Rune");
            prop_assert_eq!(count_seen(field, caret.min(near)..caret.max(near)), 0);
            let count = count_seen(field, start..end);
            let is_space = field.text[start as usize..end as usize].trim_matches([' ', '\t']).is_empty();
            prop_assert!(is_word || count == 1 || count == 0 && is_space, "{} characters", count);
        }
        press_with(&mut rt, key, mods);
        if text(&rt) != source {
            rt.update(|s, tx| travel(s, tx, Way::Undo, 1));
            prop_assert_eq!(text(&rt), source);
        }
    }
}
