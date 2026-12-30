use super::*;
use crate::pieces::split;
use nagira_core::newline::{dominant, normalize};

mod beside;
mod keys;
mod levels;
mod links;

const ENDINGS: [LineEnding; 3] = [LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr];

/// A text with a caret, and what the last edit left for the next one.
pub(super) struct Page {
    pub text: String,
    pub caret: u32,
    ending: LineEnding,
    kept: Kept,
    typed: Backslashes,
}

impl Page {
    /// The text of `shown`, with the caret where its `|` is.
    pub fn new(shown: &str) -> Self {
        let caret = shown.rfind('|').expect("the caret is marked");
        Self {
            text: [&shown[..caret], &shown[caret + 1..]].concat(),
            caret: caret as u32,
            ending: dominant(shown),
            kept: Kept::default(),
            typed: Backslashes::default(),
        }
    }

    pub fn shown(&self) -> String {
        let (before, after) = self.text.split_at(self.caret as usize);
        format!("{before}|{after}")
    }

    /// Makes an edit with a rule, and says whether it did anything.
    fn edit(&mut self, rule: impl FnOnce(Spot<'_>, &Kept) -> Option<Edited>) -> bool {
        let split = split(&self.text);
        let caret = self.caret;
        let piece = split
            .pieces
            .iter()
            .position(|piece| piece.range.start <= caret && caret <= piece.content.end)
            .unwrap_or(split.pieces.len().saturating_sub(1));
        let spot = Spot {
            text: &self.text,
            ending: self.ending,
            split: &split,
            piece,
        };
        let Some(edited) = rule(spot, &self.kept) else {
            return false;
        };
        let before = self.text.clone();
        self.text = edited.made.apply(&before).expect("the range fits");
        assert!(self.text.is_char_boundary(edited.caret as usize));
        self.caret = edited.caret;
        self.typed.clone_from(&edited.kept.backslashes);
        self.kept = edited.kept;
        true
    }

    /// Types `new` in one go. Returns whether it was written.
    pub fn put(&mut self, new: &str) -> bool {
        if split(&self.text).pieces.is_empty() {
            return self.put_on_row(new);
        }
        let at = ByteRange::new(self.caret, self.caret);
        let (text, typed) = (self.text.clone(), self.typed.clone());
        self.edit(|spot, kept| {
            let mut edited = insert(spot, at, new, kept)?;
            edited.kept.backslashes = typed.after_paste(&text, spot.split, &edited, at, new);
            Some(edited)
        })
    }

    /// As [`Page::put`], for text that is typed and not Markdown.
    pub fn type_text(&mut self, new: &str) -> bool {
        let (text, before) = (self.text.clone(), split(&self.text));
        let typed = self.typed.clone();
        let at = ByteRange::new(self.caret, self.caret);
        if before.pieces.is_empty() {
            let (ending, caret, kept) = (self.ending, self.caret, self.kept.clone());
            let insert = |new: &str| insert_on_row(&text, ending, &before, caret, new, &kept);
            return self.make(insert_typed(&text, &before, at, new, &typed, insert));
        }
        self.edit(|spot, kept| {
            insert_typed(&text, &before, at, new, &typed, |new| {
                insert(spot, at, new, kept)
            })
        })
    }

    fn put_on_row(&mut self, new: &str) -> bool {
        let edited = insert_on_row(
            &self.text,
            self.ending,
            &split(&self.text),
            self.caret,
            new,
            &self.kept,
        );
        self.make(edited)
    }

    fn make(&mut self, edited: Option<Edited>) -> bool {
        let Some(edited) = edited else {
            return false;
        };
        let before = self.text.clone();
        self.text = edited.made.apply(&before).expect("the range fits");
        self.caret = edited.caret;
        self.typed.clone_from(&edited.kept.backslashes);
        self.kept = edited.kept;
        true
    }

    /// Puts `new` in place of the `old` beside the caret.
    fn replace(&mut self, old: &str, new: &str) {
        let range = self.find(old);
        assert!(self.edit(|spot, kept| insert(spot, range, new, kept)));
    }

    /// Deletes the `old` before the caret, as a key does.
    pub fn remove(&mut self, old: &str) {
        self.remove_range(self.find(old));
    }

    /// Deletes the `len` bytes behind the caret, as a key does.
    pub fn remove_next(&mut self, len: usize) {
        self.remove_range(ByteRange::new(self.caret, self.caret + len as u32));
    }

    fn remove_range(&mut self, range: ByteRange) {
        let (text, before) = (self.text.clone(), split(&self.text));
        let typed = self.typed.clone();
        self.edit(|spot, kept| {
            insert_typed(&text, &before, range, "", &typed, |_| {
                Some(delete(spot, range, kept))
            })
        });
    }

    fn delete(&mut self, old: &str) {
        let range = self.find(old);
        assert!(self.edit(|spot, kept| Some(delete(spot, range, kept))));
    }

    /// The last `old` before the caret, or else the first one after it.
    fn find(&self, old: &str) -> ByteRange {
        let before = self.text[..self.caret as usize].rfind(old);
        let start = before.or_else(|| self.text.find(old));
        let start = start.expect("the text has it") as u32;
        ByteRange::new(start, start + old.len() as u32)
    }

    /// Moves the caret, as a click does.
    pub fn go_to(&mut self, caret: usize) {
        self.caret = caret as u32;
        self.kept = Kept::default();
    }

    fn move_away_and_back(&mut self) {
        self.kept = Kept::default();
    }
}

/// Checks an edit in each line ending.
pub(super) fn check(before: &str, edit: impl Fn(&mut Page), after: &str) {
    for ending in ENDINGS {
        let mut page = Page::new(&normalize(before, ending));
        page.ending = ending;
        edit(&mut page);
        assert_eq!(page.shown(), normalize(after, ending), "from {before:?}");
    }
}

pub(super) fn types(before: &str, new: &str, after: &str) {
    let write = |page: &mut Page| {
        for character in new.chars() {
            assert!(
                page.type_text(&character.to_string()),
                "{character:?} in {before:?}"
            );
        }
    };
    check(before, write, after);
}

fn deletes(before: &str, old: &str, after: &str) {
    check(
        before,
        |page| page.delete(&normalize(old, page.ending)),
        after,
    );
}

#[test]
fn an_image_whose_text_has_a_line_break_is_no_line_break() {
    deletes("![a\nb](u)x|", "x", "![a\nb](u)|");
    deletes("x|![a\nb](u)", "x", "|![a\nb](u)");
    deletes("![a\nb](u) x|", "x", "![a\nb](u) |");
    types("![a\nb](u)x|", " ", "![a\nb](u)x |");
    types("![a\nb](u)|x", " ", "![a\nb](u) |x");
}

#[test]
fn text_takes_the_format_before_it_but_not_a_link_or_code() {
    types("**ab|** c", "x", "**abx|** c");
    types("[a|](u)", "x", "[a](u)x|");
    types("`a|`", "x", "`a`x|");
    types("[*a*|](u)", "x", "[*a*](u)x|");
    types("**[a|](u)**", "x", "**[a](u)x|**");
    types("[a|b](u)", "x", "[ax|b](u)");
    types("`a|b`", "x", "`ax|b`");
}

#[test]
fn text_at_the_start_of_a_line_takes_the_format_after_it() {
    types("|**a**", "x", "**x|a**");
    types("b\n|**a**", "x", "b\n**x|a**");
}

#[test]
fn a_space_goes_out_of_formatted_text_and_back_in() {
    types("**a|**", " ", "**a** |");
    types("**a|**", " x", "**a x|**");
    types("**a|** b", " x", "**a x|** b");
    types("__a|__", " x", "__a x|__");
    types("[a|](u)", " ", "[a](u) |");
    let away = |page: &mut Page| {
        page.put(" ");
        page.move_away_and_back();
        page.put("x");
    };
    check("**a|**", away, "**a** x|");
}

#[test]
fn deleting_keeps_the_marks_in_pairs() {
    deletes("**ab|**", "b", "**a|**");
    deletes("**a|**", "a", "|");
    deletes("**a** |b", " ", "**a|**b");
    deletes("**a b|**", "b", "**a** |");
    deletes("x **a|** y", "a", "x | y");
    deletes("# **a|**", "a", "# |");
    deletes("a|\n===\n\nb", "a", "|\n\nb");
}

#[test]
fn what_stands_for_one_character_goes_whole() {
    deletes("a\\*|b", "\\*", "a|b");
    deletes("a&amp;|b", "&amp;", "a|b");
    deletes("a![x](u)|b", "![x](u)", "a|b");
    deletes("a\\*|b", "*", "a|b");
}

#[test]
fn a_sign_typed_inside_an_escape_stays_out_of_the_text_before_it() {
    let end = "\n\n[b]: v";
    for before in ["[b]", "[b](v)", "**b**"] {
        for sign in ["`", "*"] {
            types(
                &[before, "\\|", sign, end].concat(),
                sign,
                &[before, sign, "|\\", sign, end].concat(),
            );
        }
    }
}

#[test]
fn a_typed_backslash_escapes_nothing() {
    // Before a line break, and before the end of a line.
    types("a|\nb", "\\x", "a\\\\x|\nb");
    types("- a|\n  b", "\\x", "- a\\\\x|\n  b");
    types("> a|\n> b\n", "\\x", "> a\\\\x|\n> b\n");
    types("a|", "\\x", "a\\\\x|");
    types("# a|\n\nb", "\\x", "# a\\\\x|\n\nb");
    for sign in "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{}~".chars() {
        types(&format!("a|{sign}b"), "\\x", &format!("a\\\\x|{sign}b"));
    }
    types("a|&amp;", "\\x", "a\\\\x|&amp;");
    types("a|\\*", "\\x", "a\\\\x|\\*");
    types("**a|**", "\\x", "**a\\\\x|**");
    types("[a|](u)", "\\x", "[a](u)\\\\x|");
}

#[test]
fn a_path_can_be_typed_in_text() {
    types("in | now", "C:\\new\\_a", "in C:\\\\new\\\\_a| now");
    types("a|b", "\\\\x", "a\\\\\\\\x|b");
    types("`a|b`", "\\x", "`a\\x|b`");
}

#[test]
fn a_backslash_goes_as_a_whole_and_leaves_the_others() {
    let back = |page: &mut Page| {
        page.put("\\");
        page.delete("\\\\");
    };
    check("a|*b", back, "a|*b");
    check("a|\nb", back, "a|\nb");
    // The others are as they were.
    types("\\* a|*b \\", "\\", "\\* a\\\\|*b \\");
    // Without what comes after it, it is still one.
    check(
        "a|*",
        |page| {
            page.put("\\");
            page.delete("*");
            page.put("x");
        },
        "a\\\\x|",
    );
    let paste = |page: &mut Page| {
        page.put(&normalize("\\*\nc\\", page.ending));
    };
    check("a|*b", paste, "a\\*\nc\\\\|*b");
    check("a| b", paste, "a\\*\nc\\| b");
    // Of pasted text, only the last one is beside what was there.
    check(
        "a|*b",
        |page| {
            page.put("\\*c\\");
        },
        "a\\*c\\\\|*b",
    );
    check(
        "a|*b",
        |page| {
            page.put("\\\\");
        },
        "a\\\\|*b",
    );
}

#[test]
fn a_backslash_as_the_first_text_escapes_no_mark_or_sign() {
    let first = |before: &str, new: &'static str, after: &str| {
        let edit = |page: &mut Page| {
            page.delete("a");
            page.put(&normalize(new, page.ending));
            page.put("x");
        };
        check(before, edit, after);
    };
    first("**a|**", "\\", "**\\\\x|**");
    first("- *a|*\n- b", "\\", "- *\\\\x|*\n- b");
    first("# ~~a|~~ #", "\\", "# ~~\\\\x|~~ #");
    first("- **a|**\n\n  b", "\\", "- **\\\\x|**\n\n  b");
    first("**a|**", "p\\\n\nq\\", "**p\\\\**\n\n**q\\\\x|**");
    first("# a|#", "\\", "# \\\\x|#");
    // Without marks or a sign after it, one is enough. Inline code has no escapes.
    first("- a|\n- b", "\\", "- \\x|\n- b");
    let code = |page: &mut Page| {
        page.kept.formats = Some(Formats {
            code: Some(true),
            ..Formats::default()
        });
        page.put("\\");
    };
    check("|", code, "`\\|`");
}

#[test]
fn a_backslash_that_makes_text_of_a_block_escapes_nothing() {
    types("|<div>\nb", "\\x", "\\\\x|<div>\nb");
    types("> |<div>\n> b", "\\x", "> \\\\x|<div>\n> b");
    types("|[b]: v", "\\x", "\\\\x|[b]: v");
    types("<div>\n|*a*", "\\x", "<div>\n\\x|*a*");
    types("<b|>", "\\x", "<b\\\\x|>");
    types("<div|>\n*a*", "\\x", "<div\\\\x|>\n*a*");
    types("[d|]: v", "\\x", "[d\\\\x|]: v");
    types("[d]|: v", "\\x", "[d]\\\\x|: v");
}

#[test]
fn a_backslash_in_long_html_or_source_is_written_once() {
    let html = |caret: &str| {
        format!(
            "<div>\n{}{caret}<i>x</i>\n{0}</div>\n",
            "<i>x</i>\n".repeat(63)
        )
    };
    types(&html("|"), "\\", &html("\\|"));
    let words = |caret: &str| format!("{}{caret}*a* b\n{0}", "*a* b\n".repeat(3000));
    types(&words("|"), "\\", &words("\\|"));
}

#[test]
fn a_backslash_that_makes_another_block_is_written_once() {
    types("[d]:|\nb c", "\\", "[d]:\\|\nb c");
    let paste = |page: &mut Page| {
        page.put(&normalize("p\nq\\", page.ending));
    };
    check("<|*a*", paste, "<p\nq\\|*a*");
}

#[test]
fn a_backslash_that_makes_blocks_with_text_escapes_nothing() {
    types("a\n1. |\nb", "\\x", "a\n1. \\\\x|\nb");
    let paste = |page: &mut Page| {
        page.put(&normalize("p\nq\\", page.ending));
        page.put("x");
    };
    check("[d]:|*a*", paste, "[d]:p\nq\\\\x|*a*");
    check("# `|`", paste, "# `p\nq\\\\x|`");
}

#[test]
fn a_backslash_that_makes_text_of_code_escapes_nothing() {
    let text = "- \n      | a | $x$ |\n  |---|---|\n  | $x$ |\n";
    let pieces = split(text);
    let at = Spot {
        text,
        ending: LineEnding::Lf,
        split: &pieces,
        piece: 0,
    };
    let edited = insert(at, ByteRange::new(2, 2), "\\", &Kept::default()).expect("an edit");
    let after = edited.made.apply(text).expect("a place in the text");
    assert_eq!(after, text.replacen("- ", "- \\\\", 1));
    assert_eq!(edited.caret, 4);
}

#[test]
fn a_pasted_backslash_in_place_of_one_escapes_nothing() {
    for (text, range, after) in [
        ("a\\\\*b* c", 1..3, "ap\n\nq\\\\*b* c"),
        ("a b\\\\\nc", 2..5, "a p\n\nq\\\\\nc"),
    ] {
        let mut page = Page::new(&[text, "|"].concat());
        let range = ByteRange::new(range.start, range.end);
        assert!(page.edit(|spot, kept| insert(spot, range, "p\n\nq\\", kept)));
        assert_eq!(page.text, after);
        assert_eq!(page.caret as usize, after.rfind('\\').expect("one") + 1);
    }
    // The sign after it was there before too.
    let mut page = Page::new("# [a]: v\\**é1. *b*<b>**|");
    let range = page.find("\\**é1. *");
    assert!(page.edit(|spot, kept| insert(spot, range, "\\", kept)));
    assert_eq!(page.shown(), "# [a]: v\\\\|**b*<b>**");
}

#[test]
fn a_backslash_that_was_there_stays_out_of_the_edit() {
    let mut page = Page::new("ab\\ c|");
    let range = page.find("b\\");
    let edit = |spot: Spot<'_>, kept: &Kept| {
        let edited = insert(spot, range, "\\", kept)?;
        assert_eq!(edited.made.range, ByteRange::new(1, 2));
        assert_eq!(edited.made.text, "");
        Some(edited)
    };
    assert!(page.edit(edit));
    assert_eq!(page.shown(), "a\\| c");
}

#[test]
fn a_backslash_over_formats_keeps_them_as_a_letter_does() {
    for (text, range, after) in [
        ("[l m](u) **a *b* c** +", 1..12, "[\\\\](u) ***b* c** +"),
        ("a[l m](u)**x y** c", 4..12, "a[l \\\\](u) **y** c"),
        ("**x y** *x*", 4..8, "**x** \\\\*x*"),
    ] {
        let mut page = Page::new(&[text, "|"].concat());
        let range = ByteRange::new(range.start, range.end);
        assert!(page.edit(|spot, kept| insert(spot, range, "\\", kept)));
        assert_eq!(page.text, after);
    }
}

#[test]
fn a_backslash_before_a_pasted_blank_line_escapes_no_mark() {
    let paste = |page: &mut Page| {
        page.put(&normalize("p\\\n\nq", page.ending));
    };
    check("**a|b**", paste, "**ap\\\\**\n\n**q|b**");
    check("`a|b`", paste, "`ap\\`\n\n`q|b`");
    check("a|b", paste, "ap\\\n\nq|b");
}

#[test]
fn a_deleted_word_typed_again_looks_as_it_did() {
    let again = |word: &'static str, new: &'static str| {
        move |page: &mut Page| {
            page.delete(word);
            for character in new.chars() {
                assert!(page.put(&character.to_string()));
            }
        }
    };
    check("Hello| world", again("Hello", "Hi"), "Hi| world");
    check(
        "- Hello| world\n  - b",
        again("Hello", "Hi"),
        "- Hi| world\n  - b",
    );
    check("**a|**", again("a", "x"), "**x|**");
    check("_a|_", again("a", "x"), "_x|_");
    check("**one two|**", again("two", "six"), "**one six|**");
    check("x **|one two**", again("one", "six"), "x **six| two**");
    check("**a**,|", again(",", "."), "**a**.|");
    check("foo\nbar|", again("bar", "baz"), "foo\nbaz|");
    check("a\nb|\nc", again("b", "x"), "a\nx|\nc");
    check("> a\n> b|\n> c", again("b", "x"), "> a\n> x|\n> c");
    check("a|\nb", again("a", "x"), "x|\nb");
    check("Foo| - bar", again("Foo", "Hi"), "Hi| - bar");
}

#[test]
fn a_word_deleted_by_letters_and_typed_again_looks_as_it_did() {
    let edit = |page: &mut Page| {
        for letter in ["o", "w", "t"] {
            page.delete(letter);
        }
        page.put("s");
    };
    check("**a two|**", edit, "**a s|**");
}

#[test]
fn a_space_or_break_without_a_neighbour_goes() {
    deletes("Hello| world", "Hello", "|world");
    deletes("- Hello| world\n  - b", "Hello", "- |world\n  - b");
    deletes(
        "- Hello| world\n\n  second",
        "Hello",
        "- |world\n\n  second",
    );
    deletes("a\nb|\nc", "b", "a|\nc");
    deletes("a \nb|\nc", "b", "a |\nc");
    let away = |page: &mut Page| {
        page.delete("Hello");
        page.move_away_and_back();
        page.put("Hi");
    };
    check("Hello| world", away, "Hi|world");
}

#[test]
fn a_letter_beside_lines_goes_alone() {
    for lines in ["$$\nx\n$$", "![a\nb](u)", "> $$\n> x\n> $$"] {
        let before = format!("{lines}a|");
        let after = format!("{lines}|");
        deletes(&before, "a", &after);
        types(&after, " b", &format!("{lines} b|"));
    }
    deletes("a|$$\nx\n$$", "a", "|$$\nx\n$$");
}

#[test]
fn a_link_without_text_goes_beside_a_formula() {
    deletes("$x$[a|](u)1", "a", "$`x`$|1");
    deletes("a $`x`$[b|](u) c", "b", "a $`x`$| c");
    deletes("1[b|](u)$x$", "b", "1|$`x`$");
    // Without it, the brackets around would be a link.
    deletes("a [$x$[b|](n)](u)", "b", "a [$x$|[](n)](u)");
    deletes("**$x$**[b|](u)**a", "b", "**$x$|**[](u)**a");
}

#[test]
fn an_exclamation_mark_in_a_link_makes_no_image() {
    types("Look [|here](u)", "!", "Look [!|here](u)");
    types("- [|here](u)", "!", "- [!|here](u)");
    types("[|a]\n\n[a]: u", "!", "[!|a]\n\n[a]: u");
}

#[test]
fn marks_beside_a_formula_stay_marks() {
    types("a |**$x$** b", "y", "a **y|$`x`$** b");
    types("|**$x$ b**", "y", "**y|$`x`$ b**");
    types("|~~$$\nx\n$$~~", "y", "~~y|$$\nx\n$$~~");
    deletes("y |**$x$**", " ", "y|$`x`$");
    deletes("**$x$** |y", " ", "$`x`$|y");
    // Text beside a link, code or bold text does not go into it to keep the formula.
    types("[b](u)|$x$", "y", "[b](u)y|$`x`$");
    types("$x$|`a`", "y", "$`x`$y|`a`");
    types("$x$|**b**", "y", "$`x`$y|**b**");
    // Nor does what was formatted lose that.
    types("**$x$|**", "s", "**$`x`$s|**");
    types("**word $x$|**", "s", "**word $`x`$s|**");
    types("**a `b` $x$| c**", "s", "**a `b` $`x`$s| c**");
    deletes("*a $x$-|*b*", "-", "*a $x$|*b*");
    deletes("~~word\u{e9}|$x$ more~~", "\u{e9}", "~~word|$`x`$ more~~");
    deletes("~~$x$[l|](u)b~~", "l", "~~$`x`$|b~~");
    // Also where the marks go and the formula was behind them.
    deletes("one |_a b_$x$", " ", "one|a b$`x`$");
    deletes("> one\n|_a b_$x$", "\n", "> one|a b$`x`$");
    deletes("$x$_a b_ |two", " ", "$`x`$a b|two");
    // Also with signs in the TeX that could be marks.
    types("**conv $f *g$| now**", "s", "**conv $`f *g`$s| now**");
    types("**a $a_{i}*b$| b**", "s", "**a $`a_{i}*b`$s| b**");
    // Behind a price too.
    types("at $5 **a $x$| b**", "$y$", "at $5 **a $`x`$$y$| b**");
    types("$5 *$x$|*", "$", "$5 *$`x`$$|*");
    // Two that become one formula, or have one between them.
    deletes("**a $$x$$-|$$y$$ b**", "-", "**a $`x`$|$`y`$ b**");
    deletes("**$$\nx\n$$ |$$\ny\n$$**", " ", "**$`\nx\n`$|$`\ny\n`$**");
    deletes("~~a $x$-|`b`$y$ c~~", "-", "~~a $`x`$|`b`$y$ c~~");
}

#[test]
fn text_becomes_a_formula_beside_marks() {
    types("$x|**b**", "$", "$x$|**b**");
    types("a |**b**", "$x$ and $y$", "a $x$ and $y$|**b**");
    types("$`x`|", "$", "$`x`$|");
    types("**a $`x`|**", "$", "**a $`x`$|**");
    types("$[a](b)|", "$", "$[a](b)$|");
    types("**$x|**", "$", "**$x$|**");
    types("$x**|b**", "$", "$x$|**b**");
    types("[$x|](u)", "$", "[$x](u)$|");
    deletes("$x$a|**b**", "a", "$x$|**b**");
    deletes("$x$|1**b**", "1", "$x$|**b**");
}

#[test]
fn text_put_in_place_of_other_text_takes_its_format() {
    check("a **b|** c", |page| page.replace("b", "x"), "a **x|** c");
    check("[abc|](u)", |page| page.replace("c", "x"), "[abx|](u)");
    check("a b| c", |page| page.replace("b", "xyz"), "a xyz| c");
}

#[test]
fn a_space_completes_a_marker() {
    types("#|", " a", "# a|");
    types("-|", " a", "- a|");
    types("1.|", " a", "1. a|");
    types("- [ ]|", " a", "- [ ] a|");
}

#[test]
fn a_space_that_markdown_cannot_hold_is_not_written() {
    for before in ["|a", "foo\n|bar", "foo |\nbar", "# |", "- |", "- [ ] |a"] {
        let mut page = Page::new(before);
        assert!(!page.put(" "), "{before:?}");
        assert_eq!(page.shown(), before);
    }
    types("foo|\nbar", " x", "foo x|\nbar");
    let mut page = Page::new("foo|    \nbar");
    assert!(page.put(" ") && !page.put(" ") && page.put("x"));
    assert_eq!(page.shown(), "foo x|    \nbar");
}

#[test]
fn markdown_can_be_typed() {
    types("|", "", "|");
    types("*word|", "*", "*word*|");
    types("**bold*|", "*", "**bold**|");
    types("a|", " **b** c", "a **b** c|");
    types("-|", "-", "--|");
    types("***|", "b***", "***b***|");
    types("![x](u)|", "y", "![x](u)y|");
    types("a  \n-|", " b", "a  \n- b|");
}

#[test]
fn text_goes_around_a_shown_line_break_as_a_whole() {
    types("> a|\n> b", "x", "> ax|\n> b");
    types("> a\n> |b", "x", "> a\n> x|b");
    deletes("> a|\n> b", "\n", "> a|b");
    deletes("> a\n> b|", "b", "> a|");
}

#[test]
fn code_is_written_as_it_is() {
    types("```\na|\n```", " *b", "```\na *b|\n```");
    deletes("> ```\n> a\n> |b\n> ```", "\n> b", "> ```\n> a|\n> ```");
    let join = |page: &mut Page| {
        // The prefix of a line is two bytes in both.
        let at = page.text.find('b').expect("the text has it") as u32 - 2;
        let ending = page.ending.as_str().len() as u32;
        let range = ByteRange::new(at - ending, at);
        assert!(page.edit(|spot, kept| Some(delete(spot, range, kept))));
    };
    check("> ```\n> a\n> |b\n> ```", join, "> ```\n> a|b\n> ```");
    check("- ```\n  a\n  |b\n  ```", join, "- ```\n  a|b\n  ```");
}

#[test]
fn text_goes_into_code_without_lines() {
    types("```\n|```", "x", "```\nx|\n```");
    types("> ```\n|> ```", "x", "> ```\n> x|\n> ```");
    types("> ```\n> |\n> ```", "x", "> ```\n> x|\n> ```");
    types("```\n|\n```", "x", "```\nx|\n```");
    types("```|", "r", "```r|");
}

#[test]
fn an_item_left_empty_makes_no_heading_of_the_text_above() {
    deletes("- a\n  - b|", "b", "- a\n\n  - |");
    deletes("x\n- b|", "b", "x\n\n- |");
    deletes("- a\n- b|", "b", "- a\n- |");
    deletes("- a\n  - bc|", "c", "- a\n  - b|");
}

#[test]
fn pasted_lines_stay_in_the_block_around_them() {
    let paste = |new: &'static str| move |page: &mut Page| assert!(page.put(new));
    check(
        "> ```\n> a|\n> ```",
        paste("x\ny"),
        "> ```\n> ax\n> y|\n> ```",
    );
    check(
        "- ```\n  a|\n  ```",
        paste("x\ny"),
        "- ```\n  ax\n  y|\n  ```",
    );
    check("a|b", paste("x\n\ny"), "ax\n\ny|b");
    check("a|b", paste("x\ny"), "ax\ny|b");
    check("> a|b", paste("x\n\ny"), "> ax\n>\n> y|b");
    check("- a|b", paste("x\n\ny"), "- ax\n\n  y|b");
    check("**a|b**", paste("x\n\ny"), "**ax**\n\n**y|b**");
    check("**a|** b", paste("x\n\ny"), "**ax**\n\n**y|** b");
    check("**a|**", paste("x\n\ny"), "**ax**\n\n**y|**");
    check("|**a**", paste("x\n\ny"), "x\n\ny|**a**");
    check("`a|b`", paste("x\n\ny"), "`ax`\n\n`y|b`");
    check("`a|`", paste("x\n\ny"), "`ax`\n\n`y|`");
    check("[a|b](u)", paste("x\n\ny"), "[ax](u)\n\n[y|b](u)");
    check("> [*a|b*](u)", paste("x\n\ny\n\nz"), {
        "> [*ax*](u)\n>\n> [*y*](u)\n>\n> [*z|b*](u)"
    });
}

#[test]
fn pasted_paragraphs_stay_in_an_item_with_a_wide_marker() {
    let paste = |page: &mut Page| assert!(page.put("x\n\ny"));
    check("- |", paste, "- x\n\n  y|");
    check("-   |", paste, "-   x\n\n    y|");
    check("-\t|", paste, "-\tx\n\n    y|");
    check(" -\t|", paste, " -\tx\n\n    y|");
    check("> 1.  |", paste, "> 1.  x\n>\n>     y|");
}

#[test]
fn a_pasted_line_break_does_not_join_the_one_below() {
    let mut page = Page::new("ab|\n\nc");
    page.ending = LineEnding::Cr;
    assert!(page.put("x\n"));
    assert_eq!(page.shown(), "abx\r\n|\n\nc");
}

fn on_row(before: &str, new: &str, kept: &Kept, after: &str) {
    let write = |page: &mut Page| {
        page.kept = kept.clone();
        assert!(page.put_on_row(new));
    };
    check(before, write, after);
}

#[test]
fn text_on_an_empty_row_is_a_paragraph() {
    let kept = Kept::default();
    on_row("|", "x", &kept, "x|");
    on_row("a\n\n|", "x", &kept, "a\n\nx|");
    on_row("a\n|\nb", "x", &kept, "a\n\nx|\n\nb");
    on_row("a\n\n|\n\nb", "x", &kept, "a\n\nx|\n\nb");
    on_row("a  \n|", "b", &kept, "a  \nb|");
    on_row("- a  \n  |", "b", &kept, "- a  \n  b|");
    on_row("> a\n>\n> |", "b", &kept, "> a\n>\n> b|");
    on_row("---|", "x", &kept, "---\n\nx|");
    on_row("| a |\n|---||", "x", &kept, "| a |\n|---|\n\nx|");
    let bold = Kept {
        formats: Some(Formats {
            strong: Some("**"),
            ..Formats::default()
        }),
        ..Kept::default()
    };
    on_row("a\n\n|\n\nb", "x", &bold, "a\n\n**x|**\n\nb");
    on_row("|", "x\n\ny", &bold, "**x**\n\n**y|**");
    assert_eq!(
        insert_on_row("", LineEnding::Lf, &split(""), 0, " ", &kept),
        None
    );
}

#[test]
fn an_edit_without_a_form_that_keeps_the_format_loses_little() {
    deletes("**x.** |b", " ", "**x**.|b");
    deletes("b| *\"x\"*", " ", "b|\"*x*\"");
    deletes("**`x`** |b", " ", "`x|`b");
    deletes("**`xy`** |b", " ", "`xy|`b");
    deletes("_a_ |b", " ", "a|b");
    deletes("`x` |`y`", " ", "`x|y`");
    deletes("2 * |3*4", " ", "2 *|3*4");
    types("a |*\"a\"*", "x", "a *x|\"a\"*");
    types("**a|**b", ".", "**a**.|b");
}

#[test]
fn one_mark_is_never_written_for_another() {
    types("**x|** __y__", " z", "**x z|** __y__");
    types("*x|* _y_", " z", "*x z|* _y_");
    deletes("**x** |__y__", " ", "**x|**__y__");
}

#[test]
fn an_edit_in_a_file_of_mixed_endings_keeps_the_others() {
    let mut page = Page::new("> **a\r\n> b|\n> c** d\r> e");
    page.put("x");
    assert_eq!(page.shown(), "> **a\r\n> bx|\n> c** d\r> e");
    page.delete("bx");
    assert_eq!(page.shown(), "> **a|\n> c** d\r> e");
    page.put("y");
    assert_eq!(page.shown(), "> **a\r\n> y|\n> c** d\r> e");
}

#[test]
fn what_is_below_an_emptied_item_stays_in_it() {
    let text = "- a\n\n  b\n\n  c\n";
    let split = split(text);
    let at = Spot {
        text,
        ending: LineEnding::Lf,
        split: &split,
        piece: 0,
    };
    let edited = delete(at, ByteRange::new(2, 3), &Kept::default());
    let empty = edited.made.apply(text).expect("a place in the text");
    assert_eq!((empty.as_str(), edited.caret), ("- \n  b\n\n  c\n", 2));
    // Typed there, text is the first block of the item again.
    let split = crate::split(&empty);
    let at = Spot {
        text: &empty,
        split: &split,
        ..at
    };
    let typed = insert(at, ByteRange::new(2, 2), "x", &edited.kept).expect("an edit");
    let after = typed.made.apply(&empty).expect("a place in the text");
    assert_eq!(after, text.replacen('a', "x", 1));
}

#[test]
fn code_keeps_its_indent_when_a_tab_goes() {
    for (text, after) in [("-\t\tco\n", "-\t  co\n"), (">\t\tco\n", ">\t  co\n")] {
        let split = split(text);
        let at = Spot {
            text,
            ending: LineEnding::Lf,
            split: &split,
            piece: 0,
        };
        assert!(matches!(split.pieces[0].kind, PieceKind::Code(None)));
        let end = text.find('c').expect("the code") as u32;
        let range = ByteRange::new(split.pieces[0].content.start, end);
        let edited = delete(at, range, &Kept::default());
        let made = edited.made.apply(text).expect("a place in the text");
        assert_eq!(made, after);
        assert_eq!(&made[edited.caret as usize..], "co\n");
    }
}

#[test]
fn a_typed_backslash_is_seen_whatever_is_typed_behind_it() {
    for (before, after) in [
        ("|", ""),
        ("- |\n- b", "\n- b"),
        ("> a|", ""),
        ("# a|\n\nb", "\n\nb"),
        ("a\n1. |\nb", "\nb"),
    ] {
        let start = &before[..before.find('|').expect("the caret")];
        for sign in "!\"#$%&'()*+,-./:;<=>?@[]^_{}~x".chars() {
            for count in 1..=4 {
                let typed = ["\\".repeat(count), sign.to_string()].concat();
                let written =
                    [start, &"\\\\".repeat(count), &sign.to_string(), "|", after].concat();
                types(before, &typed, &written);
            }
        }
    }
    types("|", "\\\\server\\share", "\\\\\\\\server\\\\share|");
    types("|", "C:\\*.txt", "C:\\\\*.txt|");
    types("2 | 3", "\\*", "2 \\\\*| 3");
    // The sign makes what it makes behind any other text.
    types("|", "\\*a*", "\\\\*a*|");
}

#[test]
fn a_backslash_typed_beside_a_formula_is_text() {
    types("|$a$", "\\", "\\\\|$a$");
    types("$a$|", "\\", "$a$\\\\|");
    types("a |$`b`$", "\\c", "a \\\\c|$`b`$");
    // Between prices too.
    types("$5 a|b $6", "\\", "$5 a\\\\|b $6");
    types("|a$", "\\$", "\\\\$|a$");
}

#[test]
fn commands_leave_typed_backslashes_as_they_are() {
    let mut page = Page::new("a \\\\+b c|");
    let range = page.find("\\\\+b");
    let bold = |page: &Page, range| {
        let shifted = set_format(&page.text, &split(&page.text), range, Format::Strong);
        shifted.expect("a change").edited
    };
    let edited = bold(&page, range);
    page.make(Some(edited));
    assert_eq!(page.text, "a **\\\\+b** c");

    let mut page = Page::new("a b\\\\ c|");
    let range = page.find("b\\\\");
    let link = |page: &Page, label: &str, address: &str| {
        let split = split(&page.text);
        let shifted = set_link(&page.text, page.ending, &split, range, label, address);
        shifted.map(|shifted| shifted.edited)
    };
    let parts = link_at(&page.text, &split(&page.text), range).expect("a text");
    assert_eq!(parts.text, "b\\");
    let edited = link(&page, &parts.text, "u");
    page.make(edited);
    assert_eq!(page.text, "a [b\\\\](u) c");
}

#[test]
fn a_backslash_typed_over_what_made_the_block_shows_once() {
    for (text, old, after) in [
        ("[d]: [l *m*](u)|", "l *m", "[d]: [\\|](u)"),
        // It stays code.
        ("- \t\t**d e****|", "\t\t*", "- \t  \\|*d e****"),
    ] {
        let mut page = Page::new(text);
        let range = page.find(old);
        let before = split(&page.text);
        let source = page.text.clone();
        page.edit(|spot, kept| {
            insert_typed(
                &source,
                &before,
                range,
                "\\",
                &Backslashes::default(),
                |new| insert(spot, range, new, kept),
            )
        });
        assert_eq!(page.shown(), after);
    }
}
