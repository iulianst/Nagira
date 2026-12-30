use proptest::prelude::*;

use super::wholes;
use crate::edit::paragraph::Paragraph;
use crate::edit::tests::{Page, check, types};
use crate::inline::{InlineKind, inlines};
use crate::pieces::split;

#[test]
fn a_typed_formula_is_the_tex_that_was_seen() {
    types("|", "$\\alpha$", "$\\alpha$|");
    types("a | b", "$\\frac{x}{\\beta}$", "a $\\frac{x}{\\beta}$| b");
    types("|", "$$\\alpha$$", "$$\\alpha$$|");
    types("|", "$`\\alpha`$", "$`\\alpha`$|");
    types("|", "$a \\\\ b$", "$a \\\\ b$|");
    types("|", "$\\{\\*\\_b\\}$", "$\\{\\*\\_b\\}$|");
    types("- a|\n- b", " $\\pi$.", "- a $\\pi$.|\n- b");
    types("> $$a\n> b|", "\\beta$$", "> $$a\n> b\\beta$$|");
    types("# |a", "$\\pi$ ", "# $\\pi$ |a");
}

#[test]
fn typed_code_and_html_have_the_backslashes_that_were_seen() {
    types("|", "`C:\\*.txt`", "`C:\\*.txt`|");
    types("|", "``C:\\new``", "``C:\\new``|");
    types("a |", "<b c=\"\\d\">", "a <b c=\"\\d\">|");
    types("a |", "<file:\\\\a>", "a <file:\\\\a>|");
}

#[test]
fn text_beside_and_text_that_becomes_no_formula_stay() {
    types("|", "$HOME\\*.txt", "$HOME\\\\*.txt|");
    types("|", "\\* $a$ \\*", "\\\\* $a$ \\\\*|");
    // Amounts.
    types("|", "$5\\6 and $7", "$5\\\\6 and $7|");
    // The sign after the backslash would be text, so this is no formula without the second one.
    types("|", "$a\\$", "$a\\\\$|");
    // These were in the file.
    types("|\\\\alpha$", "$", "$|\\\\alpha$");
    // What was a formula or code before stays as it is.
    types("$a\\\\b$ |", "$c$", "$a\\\\b$ $c$|");
    types("`a\\\\b| c`", "`", "`a\\\\b`| c`");
}

#[test]
fn text_that_is_no_formula_any_more_is_as_it_was_typed() {
    types("|", "$HOME\\*:$PATH", "$HOME\\\\*:$PATH|");
    types("|", "`a\\*``", "`a\\\\*``|");
    types("|", "$\\{a\\}$ b", "$\\{a\\}$ b|");
    let back = |page: &mut Page| {
        for key in ["$", "\\", "*", "$"] {
            page.type_text(key);
        }
        assert_eq!(page.shown(), "$\\*$|");
        page.remove("$");
    };
    check("|", back, "$\\\\*|");
}

#[test]
fn letters_of_other_scripts_come_with_a_backslash() {
    let write = |page: &mut Page| assert!(page.type_text("é\\日"));
    check("|", write, "é\\\\日|");
    check("`a|b`", write, "`aé\\日|b`");
}

#[test]
fn a_backslash_typed_in_a_web_address_stays_single() {
    types("https://a.b/c|/d", "\\a", "https://a.b/c\\a|/d");
}

#[test]
fn a_backslash_deleted_beside_one_of_the_file_is_forgotten() {
    let backspace = |page: &mut Page| {
        page.type_text("\\");
        page.remove("\\\\");
        page.go_to(6);
        page.type_text("$");
    };
    check("a $|\\\\p", backspace, "a $\\\\p$|");
    // A line break right behind them.
    for (before, after) in [
        ("a $", "\n"),
        ("- $", "\n- b"),
        ("> $", "\n> b"),
        ("$", "\r\n"),
    ] {
        for is_next in [false, true] {
            let delete = |page: &mut Page| {
                page.type_text("\\");
                if is_next {
                    page.go_to(before.len());
                    page.remove_next(2);
                } else {
                    page.remove("\\\\");
                }
                page.go_to(before.len() + 2);
                page.type_text("p");
                page.type_text("$");
            };
            let start = [before, "|\\\\", after].concat();
            check(&start, delete, &[before, "\\\\p$|", after].concat());
        }
    }
}

#[test]
fn text_put_in_before_a_typed_backslash_is_told_from_it() {
    let paste = |page: &mut Page| {
        for key in ["$", "\\", "p"] {
            page.type_text(key);
        }
        page.go_to(3);
        page.put("\\\\a");
        page.go_to(9);
        page.type_text("$");
    };
    check("a |", paste, "a $\\\\a\\p$|");
    let commit = |page: &mut Page| {
        for key in ["$", "\\", "p"] {
            page.type_text(key);
        }
        page.go_to(3);
        page.type_text("\\e");
        page.go_to(9);
        page.type_text("$");
    };
    check("a |", commit, "a $\\e\\p$|");
    let twice = |page: &mut Page| {
        page.type_text("\\");
        page.go_to(3);
        page.type_text("\\");
        page.go_to(7);
        page.type_text("p");
        page.type_text("$");
    };
    check("a $|\n", twice, "a $\\\\p$|\n");
}

#[test]
fn a_web_address_has_the_typed_backslashes() {
    types("|", "https://a.b/c\\", "https://a.b/c\\\\|");
    types("|", "https://a.b/c\\d", "https://a.b/c\\d|");
    types("a |", "www.a.b/c\\d e\\f", "a www.a.b/c\\d e\\\\f|");
    types("| a|", "https://a.b/c\\d", "| ahttps://a.b/c\\\\d|");
    types("https://a.b/c\\\\|", "d\\e", "https://a.b/c\\\\d\\e|");
}

#[test]
fn a_sign_at_the_start_makes_a_formula_too() {
    let front = |page: &mut Page| {
        for key in ["\\", "p", "i", "$"] {
            page.type_text(key);
        }
        assert_eq!(page.shown(), "\\\\pi$|");
        page.caret = 0;
        page.type_text("$");
    };
    check("|", front, "$|\\pi$");
}

#[test]
fn the_backslashes_of_the_file_stay() {
    check(
        "$a \\\\ b$|c",
        |page| assert!(page.type_text(" ")),
        "$a \\\\ b$ |c",
    );
    types("$a \\\\ |", "\\pi$", "$a \\\\ \\pi$|");
    types("`a\\\\|", "\\b`", "`a\\\\\\b`|");
}

/// Types `keys` behind a text of the file, which stays as it is but for the signs around its formulas.
fn check_file(start: &str, keys: &[&str]) -> Result<(), String> {
    let mut page = Page::new(&[start, "|"].concat());
    let without_signs = |text: &str| text.replace(['$', '`', ' '], "");
    for key in keys {
        page.type_text(key);
        if !without_signs(&page.text).starts_with(&without_signs(start)) {
            return Err(format!("{start:?} and {keys:?} give {:?}", page.text));
        }
    }
    Ok(())
}

/// Types `keys`. What is seen has all that was typed but for signs: in a formula, that is its source.
fn check_seen(start: &str, keys: &[&str]) -> Result<(), String> {
    let mut page = Page::new(start);
    let mut typed = String::new();
    let is_word = |c: &char| c.is_alphanumeric() || *c == '\\';
    let before: String = start.chars().filter(is_word).collect();
    for key in keys {
        if !page.type_text(key) {
            continue;
        }
        typed.push_str(key);
        // Two ticks in a row are other signs than one.
        if typed.contains("``") {
            return Ok(());
        }
        let split = split(&page.text);
        let mut seen = String::new();
        for (index, piece) in split.pieces.iter().enumerate() {
            if !piece.kind.has_words() {
                return Ok(());
            }
            let paragraph = Paragraph::of(&page.text, &split, index);
            let formulas =
                crate::inline::literals(paragraph.source, &paragraph.piece, &split.definitions);
            // The sign behind a backslash ends the formula, though in TeX it would be a `$`. A tick there can start code.
            let is_odd = |range: &std::ops::Range<usize>| {
                let formula = &paragraph.source[range.clone()];
                formula.trim_end_matches('$').ends_with("\\\\") || formula.contains("\\`")
            };
            if formulas.iter().any(is_odd) {
                return Ok(());
            }
            assert!(wholes(&paragraph).len() >= formulas.len());
            let mut formulas = formulas.into_iter().peekable();
            for shown in &paragraph.reading.shown {
                while formulas
                    .next_if(|range| range.end <= shown.range.start)
                    .is_some()
                {}
                let is_tex = formulas
                    .peek()
                    .is_some_and(|range| range.start <= shown.range.start);
                seen.push_str(if is_tex {
                    &paragraph.source[shown.range.clone()]
                } else {
                    &shown.text
                });
            }
        }
        let seen: String = seen.chars().filter(is_word).collect();
        let wanted: String = typed.chars().filter(is_word).collect();
        if seen != before.clone() + &wanted {
            return Err(format!("{start:?}, {typed:?} gives {:?}", page.text));
        }
    }
    Ok(())
}

/// Where the formulas of `text` are.
fn formulas(text: &str) -> Vec<std::ops::Range<usize>> {
    let split = split(text);
    let inlines = split
        .pieces
        .iter()
        .flat_map(|piece| inlines(text, piece, &split.definitions));
    inlines
        .filter(|inline| matches!(inline.kind, InlineKind::Math { .. }))
        .map(|inline| inline.range.start as usize..inline.range.end as usize)
        .collect()
}

/// Types and deletes at places of a text where each `é` has backslashes of the file behind it. Those stay as they are.
fn check_places(start: &str, steps: &[(usize, &str)]) -> Result<(), String> {
    let count = |text: &str| (text.matches('é').count(), text.matches("é\\\\").count());
    let mut page = Page::new(&[start, "|"].concat());
    let mut wanted = count(start);
    for (place, key) in steps {
        let text = page.text.clone();
        // The caret is never between two backslashes that show as one, and the pair is not taken from its letter.
        let can_be = |at: &usize| {
            let before = text.as_bytes()[..*at].iter().rev();
            let is_apart = before.take_while(|&&byte| byte == b'\\').count() % 2 == 0;
            let can_split = matches!(*key, "gone" | "gone next");
            text.is_char_boundary(*at) && is_apart && (can_split || !text[..*at].ends_with('é'))
        };
        let places: Vec<_> = (0..=text.len()).filter(can_be).collect();
        page.go_to(places[place % places.len()]);
        match *key {
            // A document without a block has nothing to delete.
            "delete" if crate::split(&text).pieces.is_empty() => {}
            "delete" => {
                let at = page.caret as usize;
                // A formula goes whole, with what the file has in it.
                let typed = text[at..].chars().next();
                let typed = typed.filter(|_| !formulas(&text).iter().any(|it| it.contains(&at)));
                if let Some(sign) = typed.filter(|c| "$`ab ".contains(*c)) {
                    page.remove_next(sign.len_utf8());
                }
            }
            // Typed and deleted again, also right before those of the file.
            "gone" | "gone next" => {
                page.type_text("\\");
                let caret = page.caret as usize;
                let written = page.text.len().saturating_sub(text.len());
                let own = "\\".repeat(written);
                // The edit can do more, such as end a line or write an earlier backslash twice.
                let (above, below) = page.text.split_at(caret);
                let rest = above.strip_suffix(&own);
                // What made a formula of the text is in that, and goes with all of it.
                let is_text = !formulas(&page.text)
                    .iter()
                    .any(|it| it.contains(&(caret - 1)));
                let is_all =
                    is_text && written > 0 && rest.is_some() && rest == text.strip_suffix(below);
                if is_all && *key == "gone" {
                    page.remove(&own);
                } else if is_all {
                    page.go_to(caret - written);
                    page.remove_next(written);
                }
            }
            "paste" => {
                if page.put("é\\\\") {
                    wanted = (wanted.0 + 1, wanted.1 + 1);
                }
            }
            key => {
                page.type_text(key);
            }
        }
        if count(&page.text) != wanted {
            return Err(format!(
                "{text:?} at {place} and {key:?} give {:?}",
                page.text
            ));
        }
    }
    Ok(())
}

/// Types `keys` beside the formulas of the file. These stay, and each typed backslash is seen once.
fn check_beside(start: &str, keys: &[&str]) -> Result<(), String> {
    const OWN: &str = "é\\,\\\\ü";
    let mut page = Page::new(&start.replace('é', OWN));
    let seen = |page: &Page| {
        let split = split(&page.text);
        let (mut own, mut signs, mut is_odd) = (0, 0, false);
        for (index, piece) in split.pieces.iter().enumerate() {
            for inline in inlines(&page.text, piece, &split.definitions) {
                if let InlineKind::Math { tex, .. } = inline.kind {
                    own += usize::from(tex == OWN);
                    signs += tex.matches('\\').count();
                    // The sign behind the last backslash ends the formula, so that is written twice.
                    is_odd |= tex.ends_with("\\\\");
                }
            }
            if piece.kind.has_words() {
                let paragraph = Paragraph::of(&page.text, &split, index);
                let shown = paragraph.reading.shown.iter();
                signs += shown.filter(|shown| shown.text == "\\").count();
            }
        }
        (own, signs, is_odd)
    };
    let (own, mut signs, _) = seen(&page);
    for key in keys {
        let before = page.shown();
        signs += usize::from(page.type_text(key) && *key == "\\");
        let now = seen(&page);
        if now.2 {
            return Ok(());
        }
        if (now.0, now.1) != (own, signs) {
            return Err(format!("{before:?} and {key:?} give {:?}", page.shown()));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn typing_changes_no_backslash_of_the_file(
        start in prop::collection::vec(
            prop::sample::select(vec!["\\", "\\\\", "\\{", "$", "`", "a", " ", "$$", "<b c=\"", ">"]),
            1..8,
        ),
        keys in prop::collection::vec(
            prop::sample::select(vec!["\\", "\\", "$", "`", "a", "{", " ", ">"]),
            1..12,
        ),
    ) {
        let start = ["a", &start.concat()].concat();
        prop_assert_eq!(check_file(start.trim_end(), &keys), Ok(()));
    }

    #[test]
    fn typed_code_and_formulas_are_as_seen(
        start in prop::sample::select(vec!["|", "a|", "a |", "> a\n> |", "# |", "- a |"]),
        sign in prop::sample::select(vec!["$", "`"]),
        keys in prop::collection::vec(
            prop::sample::select(vec!["\\", "\\", "\\", "end", "end", "a", "b", "7", "+", "{", " ", "."]),
            1..14,
        ),
    ) {
        let keys: Vec<_> = keys.iter().map(|key| if *key == "end" { sign } else { key }).collect();
        prop_assert_eq!(check_seen(start, &keys), Ok(()));
    }

    #[test]
    fn typing_beside_formulas_keeps_them_and_shows_each_backslash(
        start in prop::sample::select(vec![
            "|$é$ b", "$é$|", "a $`é`$|$`é`$ b", "$$é$$ |$é$", "> a\n> $é$|\n> b", "- $`é`$|\n- b", "**$é$| b** $é$", "# a |$é$\n",
            "a $5 | $é$", "$$\né\n$$|",
        ]),
        keys in prop::collection::vec(
            prop::sample::select(vec!["\\", "\\", "\\", "$", "$", "a", "5", " ", ".", "{"]),
            1..10,
        ),
    ) {
        prop_assert_eq!(check_beside(start, &keys), Ok(()));
    }

    #[test]
    fn edits_anywhere_change_no_backslash_of_the_file(
        start in prop::collection::vec(
            prop::sample::select(vec!["é\\\\", "é\\\\", "$", "`", "a", "b ", "\n\n", "\n> "]),
            1..10,
        ),
        steps in prop::collection::vec(
            (any::<usize>(), prop::sample::select(vec!["\\", "\\", "$", "$", "`", "a", "delete", " ", "gone", "gone next", "paste"])),
            1..16,
        ),
    ) {
        let start = ["a", &start.concat()].concat();
        prop_assert_eq!(check_places(start.trim_end(), &steps), Ok(()));
    }
}
