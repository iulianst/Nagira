//! Headless tests of what the keys delete beside hidden marks: what is seen there.

use proptest::prelude::*;
use rune::{Ime, Key, KeyEvent, KeyPlatform, Mods, Runtime, TextEdit};

use super::backslash_tests::seen;
use crate::State;
use crate::page::cells::tests::{open, shown, types};
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::text;
use crate::tests::helpers::settle;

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

/// Deletes by words.
fn by_words() -> Mods {
    Mods {
        cmd: true,
        ctrl: true,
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
    let mut rt = open("a one ¦\ntwo\n");
    press_with(&mut rt, Key::Backspace, by_words());
    assert_eq!(text(&rt), "a \ntwo\n");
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

/// The ways to delete, or to type over, what is on one side of the caret.
fn ways() -> Vec<(Vec<Press>, &'static str)> {
    let plain = Mods::default();
    let mut ways = vec![(vec![(Key::Backspace, shift(), 1)], "")];
    for (key, arrow) in [(Key::Backspace, Key::Left), (Key::Delete, Key::Right)] {
        for mods in [plain, by_words()] {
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
}
