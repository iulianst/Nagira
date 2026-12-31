//! Enter, Backspace, Delete and Tab.

use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Key {
    Enter,
    HardBreak,
    Backspace,
    Delete,
    Tab,
    Untab,
}
use Key::{Backspace, Delete, Enter, HardBreak, Tab, Untab};

impl Page {
    /// Presses a key as the page does. Returns whether it did anything.
    fn press(&mut self, key: Key) -> bool {
        let split = split(&self.text);
        let (text, ending, caret) = (self.text.clone(), self.ending, self.caret);
        let inside = Spot::find(&text, ending, &split, caret);
        let edited = match (inside, key) {
            (None, Enter) => enter_on_row(&text, ending, caret),
            (None, Backspace) => backspace_on_row(&text, ending, &split, caret),
            (None, Delete) => delete_on_row(&text, ending, &split, caret),
            (None, _) => None,
            (Some(at), Enter) => enter(at, caret),
            (Some(at), HardBreak) => hard_break(at, caret),
            (Some(at), Tab) => indent(at, caret),
            (Some(at), Untab) => unindent(at, caret),
            (Some(at), Backspace) => match before(at, caret) {
                Some(range) => Some(delete(at, range, &self.kept)),
                None => backspace_at_start(at, None),
            },
            (Some(at), Delete) => delete_at_end(at, None),
        };
        let Some(edited) = edited else {
            return false;
        };
        self.text = edited.made.apply(&text).expect("the range fits");
        self.caret = edited.caret;
        self.kept = edited.kept;
        true
    }
}

/// What is before the caret in its piece.
fn before(at: Spot<'_>, caret: u32) -> Option<ByteRange> {
    let content = at.piece().content;
    if caret < content.start || (caret == content.start && !content.is_empty()) {
        return None;
    }
    if caret <= content.end && is_in_words(at.piece(), content) {
        let shown = read(at.text, at.piece(), &at.split.definitions).shown;
        let last = shown
            .iter()
            .rfind(|shown| shown.range.end <= caret as usize)?;
        return Some(ByteRange::new(
            last.range.start as u32,
            last.range.end as u32,
        ));
    }
    if caret == content.start {
        return None;
    }
    // The prefix of a line is hidden, so what is before its text is the line break.
    let line = line_start(at.text, caret as usize).max(content.start as usize);
    let is_start = line + at.piece().line_prefix(at.text, line) == caret as usize;
    let caret = if is_start { line as u32 } else { caret };
    let text = &at.text[..caret as usize];
    let length = if text.ends_with("\r\n") {
        2
    } else {
        text.chars().next_back()?.len_utf8()
    };
    Some(ByteRange::new(caret - length as u32, caret))
}

pub(super) fn presses(key: Key, before: &str, after: &str) {
    check(
        before,
        |page| assert!(page.press(key), "{key:?} in {before:?}"),
        after,
    );
}

fn does_nothing(key: Key, before: &str) {
    check(
        before,
        |page| {
            assert!(
                !page.press(key),
                "{key:?} in {before:?} -> {:?}",
                page.shown()
            );
        },
        before,
    );
}

#[test]
fn enter_splits_a_paragraph_or_heading() {
    presses(Enter, "a|b", "a\n\n|b");
    presses(Enter, "# a|b", "# a\n\n|b");
    presses(Enter, "a|b\n===", "a\n===\n\n|b");
    presses(Enter, "# a|b ##", "# a ##\n\n|b");
    presses(Enter, "# a|\nb", "# a\n\n|\n\nb");
    presses(Enter, "|# a".replace("|# ", "# |").as_str(), "|\n\n# a");
    presses(Enter, "|a", "|\n\na");
    presses(Enter, "a| b", "a\n\n|b");
    presses(Enter, "a|\nb", "a\n\n|b");
    presses(Enter, "a|", "a\n\n|");
    presses(Enter, "a|\n\nb", "a\n\n|\n\nb");
}

#[test]
fn the_text_after_enter_in_a_heading_does_not_join_the_line_below() {
    presses(Enter, "# a|b\nc", "# a\n\n|b\n\nc");
    presses(Enter, "# a|b\n---", "# a\n\n|b\n\n---");
    presses(Enter, "# a|b\n***", "# a\n\n|b\n***");
    presses(Enter, "# a|b\n# c", "# a\n\n|b\n# c");
    presses(Enter, "a|b\n===\nc", "a\n===\n\n|b\n\nc");
    presses(Enter, "# |ab\nc", "|\n\n# ab\nc");
    presses(Enter, "> # a|b\n> c", "> # a\n>\n> |b\n>\n> c");
    presses(Enter, "- # a|b\n  c", "- # a\n- |b\n\n  c");
    presses(Enter, "9. # a|b\n   c", "9. # a\n10. |b\n\n    c");
    presses(Enter, "- a|b\n  ---\n  c", "- a\n  ---\n- |b\n\n  c");
}

#[test]
fn enter_starts_the_marks_again() {
    presses(Enter, "**a|b**", "**a**\n\n**|b**");
    presses(Enter, "**a| b**", "**a**\n\n**|b**");
    presses(Enter, "**a| *b***", "**a**\n\n**|*b***");
    presses(Enter, "[a|b](u)", "[a](u)\n\n[|b](u)");
    presses(Enter, "`a|b`", "`a`\n\n`|b`");
    presses(Enter, "**a|** b", "**a**\n\n|b");
}

#[test]
fn enter_starts_the_next_item() {
    presses(Enter, "- a|", "- a\n- |");
    presses(Enter, "- a|b", "- a\n- |b");
    presses(Enter, "9. a|\n10. b", "9. a\n10. |\n10. b");
    presses(Enter, "9. a|\n   - b", "9. a\n10. |\n    - b");
    presses(Enter, "1. a\n1. b|", "1. a\n1. b\n1. |");
    presses(Enter, "- [x] a|", "- [x] a\n- [ ] |");
    presses(Enter, "- a|\n\n- b", "- a\n\n- |\n\n- b");
    presses(Enter, "- a|\n  - b", "- a\n- |\n  - b");
    presses(Enter, "- a|\n\n  - b", "- a\n\n- |\n\n  - b");
    presses(Enter, "> - a|", "> - a\n> - |");
    presses(Enter, "- # a|b", "- # a\n- |b");
    presses(Enter, "- |a", "- \n- |a");
    presses(Enter, "> - [a]: x\né| b", "> - [a]: x\né\n>\n> - |b");
    presses(Enter, "- a\n  - |b", "- a\n\n  - \n  - |b");
}

#[test]
fn a_quote_that_starts_within_a_tab_goes_on() {
    // The item takes a part of the tab, and the quote the rest.
    presses(Enter, "1. a\n\n\t>b|", "1. a\n\n\t>b\n    >\n    >|");
    presses(HardBreak, "1. a\n\n\t>b|c", "1. a\n\n\t>b\\\n    >|c");
    presses(Enter, "- a\n\n\t> b|", "- a\n\n\t> b\n    >\n    > |");
    presses(Enter, "- a\n\n\t>\tb|", "- a\n\n\t>\tb\n    >\n    > |");
    types("1.\n\t>|", "a\nb", "1.\n\t>a\n    >b|");
}

#[test]
fn a_tab_before_a_quote_stays_as_wide_as_it_was() {
    // The outer `>` gets a space on the new line, so a tab there would be four columns wide.
    let before = ">10. > \t>a|b";
    presses(HardBreak, before, ">10. > \t>a\\\n>     >  >|b");
    presses(Enter, before, ">10. > \t>a\n>     >  >\n>     >  >|b");
    presses(HardBreak, "> \t>a|b", "> \t>a\\\n> \t>|b");
}

#[test]
fn a_space_typed_after_a_quote_with_tabs_shows() {
    // The line has tabs where a new one gets spaces.
    types(
        "- a\n\n\t> ~~~\n\t>|\n\t> ~~~",
        " b",
        "- a\n\n\t> ~~~\n\t>  b|\n\t> ~~~",
    );
    types(
        ">1. > \t> <!--\n>    > \t>|\n>    > \t> -->",
        " b",
        ">1. > \t> <!--\n>    > \t>  b|\n>    > \t> -->",
    );
    // The line lacks the indent of the item, which comes with the space, as wide as the tab makes it.
    types(
        "> \t> - ~~~\n> \t>|\n> \t>   ~~~",
        " b",
        "> \t> - ~~~\n> \t>    b|\n> \t>   ~~~",
    );
    // This `>` is text.
    types("> <!--\n> -->|", " b", "> <!--\n> --> b|");
}

#[test]
fn a_line_with_other_tabs_gets_only_the_indent_it_lacks() {
    // The new line goes on as the first one, whose last `>` is further in.
    types(
        ">\t>- <!--\n> >   x\n> >|\n> >   -->",
        "b",
        ">\t>- <!--\n> >   x\n> >   b|\n> >   -->",
    );
    // The indent of code has the space after the `>` already.
    types(
        "> - >     x\n> \t>|\n>   >     z",
        " b",
        "> - >     x\n> \t>      b|\n>   >     z",
    );
    types(">     x\n>|\n>     z", " b", ">     x\n>      b|\n>     z");
    presses(
        Tab,
        "> - ~~~\n>   x\n>|\n>   ~~~",
        "> - ~~~\n>   x\n>       |\n>   ~~~",
    );
    // Here a tab is the last of the indent and the first of the code, so nothing is lacking.
    presses(Tab, "1. a\n\n\t\t|code", "1. a\n\n\t\t\t|code");
    presses(Tab, "-  ~~~\n\t|x\n   ~~~", "-  ~~~\n\t\t|x\n   ~~~");
}

#[test]
fn a_space_typed_in_a_quote_without_spaces_shows() {
    types(">~~~\n>|x\n>~~~", " ", ">~~~\n>  |x\n>~~~");
    types(">~~~\n>|\n>~~~", " a", ">~~~\n>  a|\n>~~~");
    types("><!--\n>|\n>-->", " a", "><!--\n>  a|\n>-->");
    types(">~~~\n>|\n>~~~", "a\n b", ">~~~\n>a\n>  b|\n>~~~");
    types(">~~~\n>|x\n>~~~", "a", ">~~~\n>a|x\n>~~~");
    presses(Tab, ">~~~\n>|x\n>~~~", ">~~~\n>     |x\n>~~~");
}

#[test]
fn enter_goes_out_of_an_empty_item_or_quote() {
    presses(Enter, "> a|", "> a\n>\n> |");
    presses(Enter, "- a\n- |", "- a\n\n|");
    presses(Enter, "1. a\n   - b\n   - |", "1. a\n   - b\n2. |");
    presses(Enter, "- a\n  - b\n  - |", "- a\n  - b\n- |");
    presses(Enter, "9. a\n10. |\n11. b", "9. a\n\n|\n\n11. b");
    presses(Enter, "> a\n>\n> |", "> a\n\n|");
    presses(Enter, "- a\n- |\n  - b", "- a\n\n|\n\n- b");
    does_nothing(Enter, "a\n\n|");
    does_nothing(Enter, "a\n\n|\n\nb");
}

#[test]
fn enter_after_what_has_no_text_starts_a_paragraph() {
    presses(Enter, "---|", "---\n\n|");
    presses(Enter, "![x](u)|", "![x](u)\n\n|");
    presses(Enter, "| a |\n|---||", "| a |\n|---|\n\n|");
    presses(Enter, "```\na\n```|", "```\na\n```\n\n|");
    presses(Enter, "a\n===|", "a\n===\n\n|");
}

#[test]
fn enter_in_code_adds_a_line() {
    presses(Enter, "```rust|", "```rust\n|");
    presses(Enter, "```rust|\n```", "```rust\n|\n```");
    presses(Enter, "```rust|\na\n```", "```rust\n|a\n```");
    presses(Enter, "```rust|\n\n```", "```rust\n|\n```");
    presses(Enter, "```\nx|", "```\nx\n|");
    presses(Enter, "```\n|```", "```\n\n|\n```");
    presses(Enter, "<b>\nx|", "<b>\nx\n|");
    presses(Enter, "[a]: x|", "[a]: x\n|");
    presses(Enter, "> ```\n> x|\n> ```", "> ```\n> x\n> |\n> ```");
    presses(Enter, "> ```\n|> x\n> ```", "> ```\n> \n> |x\n> ```");
}

#[test]
fn shift_enter_breaks_the_line() {
    presses(HardBreak, "a|b", "a\\\n|b");
    presses(HardBreak, "c  \nd\n\na|b", "c  \nd\n\na  \n|b");
    presses(HardBreak, "a|", "a  \n|");
    presses(HardBreak, "> a|b", "> a\\\n> |b");
    presses(HardBreak, "**a|b**", "**a\\\n|b**");
    presses(HardBreak, "**a|** b", "**a**\\\n|b");
    presses(HardBreak, "a|\nb", "a\\\n|b");
    presses(HardBreak, "```\na|\n```", "```\na\n|\n```");
    does_nothing(HardBreak, "# a|b");
    does_nothing(HardBreak, "`a|b`");
}

#[test]
fn backspace_takes_the_marker_off() {
    presses(Backspace, "# |a", "|a");
    presses(Backspace, "|a\n===", "|a");
    presses(Backspace, "# |a\nb", "|a\n\nb");
    presses(Backspace, "b\n# |a", "b\n\n|a");
    presses(Backspace, "- a\n- |b\n- c", "- a\n\n|b\n\n- c");
    presses(Backspace, "- a\n\n|b\n\n- c", "- a|b\n\n- c");
    presses(Backspace, "10. |a\n\n    b", "|a\n\nb");
    presses(Backspace, "- |a\n  - b", "|a\n\n- b");
    presses(Backspace, "- [ ] |a", "|a");
    presses(Backspace, "- a\n  - |b", "- a\n\n  |b");
    presses(Backspace, "> |a\n> b", "|a\nb");
    presses(Backspace, "x\n> |a", "x\n\n|a");
    presses(Backspace, "- a\n- |", "- a\n\n|");
    does_nothing(Backspace, "- |a\n  ```\nb");
}

#[test]
fn backspace_joins_blocks() {
    presses(Backspace, "a\n\n|b", "a|b");
    presses(Backspace, "\n\n|b", "|b");
    presses(Backspace, "# a\n\n|b\nc", "# a|b c");
    presses(Backspace, "# a\n\n|b\\\nc", "# a|b c");
    presses(Backspace, "# a\n\n|b\\\\\nc", "# a|b\\\\ c");
    // One that was typed does not hide the sign that comes behind it.
    presses(Delete, "# a\\\\|\n\n*b*", "# a\\\\|*b*");
    presses(Backspace, "a\\\\\n\n|\\*b", "a\\\\|\\*b");
    // Before a space, and in code, one is text too.
    presses(Backspace, "# a\n\n|b\\ \nc", "# a|b\\ c");
    presses(Backspace, "# a\n\n|`b\\\nc`", "# a|`b\\ c`");
    presses(Backspace, "# a\n\n|![b\\\nc](u)", "# a|![b c](u)");
    presses(
        Delete,
        "# a|\n\n> ![b\\\n> c][d]\n\n[d]: u",
        "# a|![b c][d]\n\n[d]: u",
    );
    presses(Backspace, "# a\n\n|![`b\\\nc`](u)", "# a|![`b\\ c`](u)");
    presses(
        Backspace,
        "# a\n\n|![b](u \"b\\\nc\")",
        "# a|![b](u \"b\\ c\")",
    );
    presses(Backspace, "a\n===\n\n|b\nc", "a|b\nc\n===");
    presses(Backspace, "# a #\n\n|b", "# a|b #");
    presses(Backspace, "**a**\n\n**|b**", "**a|b**");
    presses(Backspace, "`a`\n\n`` |b`c ``", "`a|` `` b`c ``");
    presses(Backspace, "> a\n>\n> |b", "> a|b");
    presses(Backspace, "> a\n\n|b\nc", "> a|b\n> c");
    presses(Backspace, "a\n\n|b\n\nc", "a|b\n\nc");
}

#[test]
fn joined_text_that_becomes_a_formula_or_an_image_stays() {
    presses(Backspace, "$5\n\n|6$", "$5|6$");
    presses(Backspace, "It is $5\n\n|or 6$ now", "It is $5|or 6$ now");
    presses(Backspace, "a *b $5\n\n|6$* c", "a *b $5|6$* c");
    presses(Backspace, "![a\n\n|b](u)", "![a|b](u)");
    presses(Backspace, "[a\n\n|](u)", "[a|](u)");
    presses(Backspace, "[\n\n|](u)", "[|](u)");
    presses(Delete, "# $a|\n# b$", "# $a|b$");
}

#[test]
fn backspace_beside_blocks_without_text() {
    presses(Backspace, "a\n\n---\n\n|b", "a\n\n|b");
    presses(Backspace, "# a\n---\n|b", "# a\n|b");
    presses(
        Backspace,
        "   + > a\n\t\t> ***\n|b",
        "   + > a\n        >\n|b",
    );
    presses(Backspace, "a\n\n```\n|b\n```", "a|\n\n```\nb\n```");
    presses(Backspace, "a\n\n```rust\n|\n```", "a\n\n|");
    presses(Backspace, "```\n|", "|");
    presses(Backspace, "```\na\n```\n\n|b", "```\na|\n```\n\nb");
    does_nothing(Backspace, "| a |\n|---|\n\n|b");
    does_nothing(Backspace, "|a");
}

#[test]
fn keys_join_the_lines_of_long_code() {
    let lines = |count: usize| "x\n".repeat(count);
    let (start, end) = (lines(crate::PIECE_LINES), lines(3));
    let long = format!("```\n{start}|{end}```");
    let joined = format!("```\n{}|{end}```", &start[..start.len() - 1]);
    presses(Backspace, &long, &joined);
    let before = format!("```\n{}|\n{end}```", &start[..start.len() - 1]);
    presses(Delete, &before, &joined);
}

#[test]
fn backspace_and_delete_on_an_empty_row() {
    presses(Backspace, "|\n>\n> ", "|");
    does_nothing(Backspace, "|\n> a");
    does_nothing(Backspace, "|\n- ");
    presses(Backspace, "> a\n>\n> |", "> a|");
    presses(Backspace, "a\n\n|", "a|");
    presses(Backspace, "a\n\n|\n\nb", "a|\n\nb");
    presses(Backspace, "a\n\n|\nb", "a|\n\nb");
    presses(Backspace, "a\n\n---\n\n|", "a\n\n|");
    presses(Backspace, "\n\n|", "|");
    presses(Delete, "a\n\n|\n\nb", "a\n\n|b");
    presses(Delete, "a\n|\nb", "a\n\n|b");
    does_nothing(Delete, "a\n\n|");
}

#[test]
fn delete_joins_the_next_block() {
    presses(Delete, "a|\n\n- b", "a|b");
    presses(Delete, "a|\n\n1. b\n2. c", "a|b\n\n2. c");
    presses(Delete, "a|\n\n- b\n  - c", "a|b\n- c");
    presses(Delete, "- a|\n- b\n- c", "- a|b\n- c");
    presses(Delete, "1. a|\n2. b\n3. c", "1. a|b\n3. c");
    presses(Delete, "1. a|\n2. b\n   1. c\n3. d", "1. a|b\n1. c\n3. d");
    presses(Delete, "> 1. a|\n> 2. b\n> 3. c", "> 1. a|b\n> 3. c");
    presses(Delete, "a|\n\n# b #", "a|b");
    presses(Delete, "a|\n\n---\n\nb", "a|\n\nb");
    presses(Delete, "a|\n\n```\nb\n```", "a\n\n```\n|b\n```");
    does_nothing(Delete, "a|");
}

#[test]
fn tab_nests_an_item() {
    presses(Tab, "- a\n- b|", "- a\n  - b|");
    presses(Tab, "- a\n- b|\n  - c", "- a\n  - b|\n    - c");
    presses(Tab, "1. a\n2. b|", "1. a\n   1. b|");
    presses(Tab, "- a\n- |", "- a\n\n  - |");
    presses(Tab, "1. a\n   1. b\n2. c|", "1. a\n   1. b\n   2. c|");
    presses(Tab, "1. a\n   * b\n2. c|", "1. a\n   * b\n   * c|");
    presses(Tab, "- a\n- [ ] b|", "- a\n  - [ ] b|");
    does_nothing(Tab, "- ```\n  a\n- b|");
    does_nothing(Tab, "- a|");
    does_nothing(Tab, "a|");
    does_nothing(Tab, "a\n\n|");
}

#[test]
fn shift_tab_takes_an_item_out() {
    presses(Untab, "- a\n  - b|\n    - c", "- a\n- b|\n  - c");
    presses(Untab, "1. a\n   - b|", "1. a\n2. b|");
    presses(Untab, "9. a\n   - b|\n   - c", "9. a\n10. b|\n    - c");
    does_nothing(Untab, "- a|");
}

#[test]
fn tab_indents_a_line_of_code() {
    presses(Tab, "```\na|b\n```", "```\n    a|b\n```");
    presses(Tab, "```\n\ta\nb|\n```", "```\n\ta\n\tb|\n```");
    presses(Tab, "> ```\n> a|\n> ```", "> ```\n>     a|\n> ```");
    presses(Untab, "```\n    a|\n```", "```\na|\n```");
    presses(Untab, "```\n\ta|\n```", "```\na|\n```");
    does_nothing(Untab, "```\na|\n```");
    // Without its indent, the line would close the code, and the blocks after it would be others.
    does_nothing(Untab, "~~~ b\n    ~~~~|\na\n~~~\na\n~~~ b\n~~~~");
}

#[test]
fn tab_in_code_without_lines_leaves_the_block_below() {
    // The `>` is code of its own, so the open code above it has no line to indent.
    for text in [">~~~\n|\t>", "0.  > ~~~\n\t|\t> a"] {
        let mut page = Page::new(text);
        let caret = page.caret;
        assert!(!page.edit(|at, _| indent(at, caret)), "{:?}", page.shown());
        assert!(
            !page.edit(|at, _| unindent(at, caret)),
            "{:?}",
            page.shown()
        );
    }
}

/// Types a text key by key. A line break is Enter, and the arrows are Tab, Shift+Tab and Shift+Enter.
fn sequence(keys: &str, after: &str) {
    for ending in ENDINGS {
        let mut page = Page::new("|");
        page.ending = ending;
        for key in keys.chars() {
            let done = match key {
                '\n' => page.press(Enter),
                '→' => page.press(Tab),
                '←' => page.press(Untab),
                '↓' => page.press(HardBreak),
                _ => page.type_letter(key),
            };
            assert!(done, "{key:?} of {keys:?} in {:?}", page.shown());
        }
        assert_eq!(page.shown(), normalize(after, ending), "from {keys:?}");
        for _ in 0..200 {
            if page.text.is_empty() {
                break;
            }
            let was = page.shown();
            assert!(
                page.press(Backspace),
                "Backspace in {was:?}, after {keys:?}"
            );
        }
        assert_eq!(page.text, "", "after {keys:?}");
    }
}

impl Page {
    fn type_letter(&mut self, key: char) -> bool {
        let split = split(&self.text);
        let place = |piece| Spot {
            text: &self.text,
            ending: self.ending,
            split: &split,
            piece,
        };
        let caret = self.caret as usize;
        let inside = (0..split.pieces.len())
            .any(|piece| (place(piece).block_start()..=place(piece).block_end()).contains(&caret));
        if inside {
            self.put(&key.to_string())
        } else {
            self.put_on_row(&key.to_string())
        }
    }
}

#[test]
fn whole_texts_can_be_typed_and_deleted() {
    sequence("a **b** cx", "a **b** cx|");
    sequence("- a\n→b\n←c\n\nd", "- a\n  - b\n- c\n\nd|");
    sequence("```rust\nx\ny\n```\nz", "```rust\nx\ny\n```\n\nz|");
    sequence("a↓b", "a  \nb|");
    sequence("---\na", "---\n\na|");
    sequence("# a\nb\n> c\nd\n\ne", "# a\n\nb\n\n> c\n>\n> d\n\ne|");
    sequence("1. a\nb\n\nc", "1. a\n2. b\n\nc|");
    sequence("- [ ] a\nb", "- [ ] a\n- [ ] b|");
    sequence("> ```\nx\ny\n```\nz", "> ```\n> x\n> y\n> ```\n>\n> z|");
    sequence("- ```\nx\ny\n```\nz", "- ```\n  x\n  y\n  ```\n\n  z|");
}

#[test]
fn a_click_on_a_box_changes_one_character() {
    for (before, after) in [
        ("- [ ] a", "- [x] a"),
        ("- [x] a", "- [ ] a"),
        ("- [X] [b]", "- [ ] [b]"),
        ("> 1. [ ] a\n> b", "> 1. [x] a\n> b"),
        ("- - [ ] a", "- - [x] a"),
        ("a\n\n- [ ] b", "a\n\n- [x] b"),
    ] {
        let split = split(before);
        let end = before.len() as u32;
        let at = Spot::find(before, LineEnding::Lf, &split, end).expect("in the item");
        let made = toggle_task(at).expect("a task");
        assert_eq!(made.apply(before).as_deref(), Some(after));
    }
    let split = split("- a");
    let at = Spot::find("- a", LineEnding::Lf, &split, 3).expect("in the item");
    assert_eq!(toggle_task(at), None);
}

#[test]
fn a_line_of_code_that_looks_blank_is_in_the_code() {
    let long = format!("```\n{}\n\nb\n```", "a\n".repeat(63));
    for text in ["a\n\n    >\n    b", "<!--\n\na\n-->", long.as_str()] {
        let split = split(text);
        for (index, piece) in split.pieces.iter().enumerate() {
            let start = piece.content.start;
            let at = Spot::find(text, LineEnding::Lf, &split, start);
            assert_eq!(at.map(|at| at.piece), Some(index), "{text:?} at {start}");
        }
    }
}

#[test]
fn a_bare_blank_line_in_code_gets_its_indent_with_the_text() {
    for (before, after) in [
        ("- ```\n  a\n|\n  b\n  ```", "- ```\n  a\n  x|\n  b\n  ```"),
        ("    a\n|\n    b", "    a\n    x|\n    b"),
        ("    a\n  |\n    b", "    a\n    x|\n    b"),
        (
            "1. p\n\n       a\n|\n       b",
            "1. p\n\n       a\n       x|\n       b",
        ),
        (
            "- <div>\n  a\n|</div>"
                .replace("|</div>", "  |</div>")
                .as_str(),
            "- <div>\n  a\n  x|</div>",
        ),
        ("> ```\n> a\n>|\n> b\n> ```", "> ```\n> a\n>x|\n> b\n> ```"),
    ] {
        check(before, |page| assert!(page.put("x")), after);
    }
}

#[test]
fn deleting_a_bare_blank_line_in_code_keeps_the_indent_below() {
    presses(
        Backspace,
        "- ```\n  a\n\n  |b\n  ```",
        "- ```\n  a\n  |b\n  ```",
    );
    presses(Backspace, "    a\r\n\r\n    |b", "    a\r\n    |b");
    presses(
        Backspace,
        "- ```\n  a\n|\n  b\n  ```",
        "- ```\n  a|\n  b\n  ```",
    );
}

#[test]
fn the_caret_in_an_indent_that_goes_stays_on_its_line() {
    presses(
        Untab,
        "- a\r\n  1. <!-- b\r\n\r\n|     c -->",
        "- a\r\n- <!-- b\r\n\r\n|  c -->",
    );
}

#[test]
fn a_line_in_an_item_right_after_a_quote_marker_has_the_whole_indent() {
    presses(Enter, ">-     a|", ">-     a\n>       |");
    presses(
        Enter,
        ">- ```\n>   a|\n>   ```",
        ">- ```\n>   a\n>   |\n>   ```",
    );
    check(
        ">-     a\n>|\n>       b",
        |page| assert!(page.put("x")),
        ">-     a\n>       x|\n>       b",
    );
}

#[test]
fn text_in_an_empty_block_does_not_join_the_line_below() {
    types("- |\na", "x", "- x|\n\na");
    types("> > |\n> a", "x", "> > x|\n>\n> a");
    types("- |\na\n===", "x", "- x|\n\na\n===");
    types("- |\n# a", "x", "- x|\n# a");
    types("- |\n- a", "x", "- x|\n- a");
    types("# |\na", "x", "# x|\na");
    types("- |\n\na", "x", "- x|\n\na");
}

#[test]
fn a_heading_emptied_in_a_quote_keeps_the_blank_line_below() {
    deletes("> # a|\n>\n> b", "a", "> # |\n>\n> b");
    deletes("> a|\n> ===\n>\n> b", "a", "> |\n>\n> b");
    deletes("- a|\n  ---\n\n  b", "a", "- |\n  b");
}

#[test]
fn a_selection_from_before_the_first_line_of_code_keeps_its_prefix() {
    for (before, gone, after, typed) in [
        (
            "> ```\n> ab\n> c\n> ```\n> z",
            6..10,
            "> ```\n> |\n> c\n> ```\n> z",
            "> ```\n> x|\n> c\n> ```\n> z",
        ),
        (
            "- ```\n  ab\n  ```",
            6..9,
            "- ```\n  |b\n  ```",
            "- ```\n  x|b\n  ```",
        ),
        ("      ab\n    d", 0..7, "    |b\n    d", "    x|b\n    d"),
        ("> <div>\n> ab", 8..11, "> <div>\n> |b", "> <div>\n> x|b"),
    ] {
        let split = split(before);
        let range = ByteRange::new(gone.start, gone.end);
        let at = Spot::find(before, LineEnding::Lf, &split, range.end).expect("in the code");
        let kept = Kept::default();
        let deleted = delete(at, range, &kept);
        let put = insert(at, range, "x", &kept).expect("it is written");
        for (edited, after) in [(deleted, after), (put, typed)] {
            let mut shown = edited.made.apply(before).expect("the range fits");
            shown.insert(edited.caret as usize, '|');
            assert_eq!(shown, after, "{before:?}");
        }
    }
}

#[test]
fn lines_put_in_an_empty_block_do_not_join_the_line_below() {
    let paste = |page: &mut Page| assert!(page.put("x\ny"));
    check("- |\na", paste, "- x\n  y|\n\na");
    check("> |\na", paste, "> x\n> y|\n\na");
}

#[test]
fn what_follows_a_tight_list_does_not_make_it_loose() {
    presses(Enter, "- a\n- b|\n\nc", "- a\n- b\n- |\n\nc");
    presses(Enter, "- a|\n\n# c", "- a\n- |\n\n# c");
    presses(
        Enter,
        "> 1. a\n> 2. b|\n>\n> c",
        "> 1. a\n> 2. b\n> 3. |\n>\n> c",
    );
    presses(Enter, "- a\n  - b|\n\nc", "- a\n  - b\n  - |\n\nc");
    presses(Enter, "- a|\n\n- b\n\nc", "- a\n\n- |\n\n- b\n\nc");
}

#[test]
fn lines_put_in_a_heading_do_not_join_the_line_below() {
    let paste = |page: &mut Page| assert!(page.put("x\ny"));
    check("# a|\nb", paste, "# ax\ny|\n\nb");
    check("# |\nb", paste, "# x\ny|\n\nb");
    check("> # a|\n> b", paste, "> # ax\n> y|\n>\n> b");
    check("# a|\n# b", paste, "# ax\ny|\n# b");
    check("# a|\n\nb", paste, "# ax\ny|\n\nb");
}

#[test]
fn shift_tab_takes_out_the_first_of_several_numbered_items() {
    presses(
        Untab,
        "- a\n  1. |b\n  2. c\n- d",
        "- a\n- |b\n\n  2. c\n- d",
    );
    presses(Untab, "- a\n  - |b\n  - c", "- a\n- |b\n  - c");
}

#[test]
fn lists_with_other_markers_are_other_lists() {
    does_nothing(Tab, "- a\n\n1. |b");
    does_nothing(Tab, "- a\n* |b");
    presses(Enter, "1. a\n\n- b|\n- c", "1. a\n\n- b\n- |\n- c");
    presses(Enter, "- a|\n\n1. b", "- a\n- |\n\n1. b");
}

#[test]
fn backspace_takes_back_a_hard_line_break() {
    presses(Backspace, "a  \n|", "a|");
    presses(Backspace, "> a  \n> |", "> a|");
    presses(Backspace, "- a  \n  |\n- b", "- a|\n- b");
    presses(Backspace, "a  \n|\n\nb", "a|\n\nb");
}

#[test]
fn text_in_a_new_item_does_not_join_the_paragraph_below() {
    let enter_x = |page: &mut Page| assert!(page.press(Enter) && page.put("x"));
    check("- # a|\n  b", enter_x, "- # a\n- x|\n\n  b");
    check("+\t# a|\n      -", enter_x, "+\t# a\n+   x|\n\n      -");
    check("- # a|\n  2. b", enter_x, "- # a\n- x|\n\n  2. b");
    check("- a|\n  ===\n  b", enter_x, "- a\n  ===\n- x|\n\n  b");
}

#[test]
fn an_item_below_the_marker_of_its_quote_has_its_own_marker() {
    presses(Enter, "- > \n  > - a|", "- > \n  > - a\n  > - |");
}

#[test]
fn an_item_with_a_wide_gap_works_without_text() {
    for (before, after) in [
        ("-   a|", "-   a\n\n|"),
        ("1.  a|", "1.  a\n\n|"),
        ("-   a|\n    - b", "-   a\n\n|\n\n  - b"),
    ] {
        let twice = |page: &mut Page| assert!(page.press(Enter) && page.press(Enter));
        check(before, twice, after);
    }
    presses(Tab, "-   a\n-   |", "-   a\n\n    -   |");
    presses(Backspace, "-   |", "|");
    let typed = |page: &mut Page| assert!(page.type_letter('x'));
    check("-   |\n  - b", typed, "-   x|\n  - b");
}

#[test]
fn text_further_down_in_an_item_leaves_its_blank_line() {
    let text = "- a\n\n  -\n    b";
    let split = split(text);
    let kept = Kept {
        blank: Some(ByteRange::new(4, 5)),
        ..Kept::default()
    };
    let caret = text.len() as u32;
    let at = Spot::find(text, LineEnding::Lf, &split, caret).expect("a piece");
    let edited = insert(at, ByteRange::new(caret, caret), "c", &kept).expect("an edit");
    assert_eq!(
        edited.made.apply(text).as_deref(),
        Some("- a\n\n  -\n    bc")
    );
}

#[test]
fn a_row_above_is_only_outside_of_a_quote() {
    let above = |text: &str, levels| {
        let split = split(text);
        let at = Spot {
            text,
            ending: LineEnding::Lf,
            split: &split,
            piece: split.pieces.len() - 1,
        };
        row_above(at, levels)?.made.apply(text)
    };
    assert_eq!(above("> > a", 0).as_deref(), Some("\n\n> > a"));
    assert_eq!(above("> > a", 1).as_deref(), Some("> \n>\n> > a"));
    assert_eq!(above("> > a", 2), None);
    assert_eq!(above("a", 1), None);
    assert_eq!(above("> a\n>\n> b", 0), None, "the quote goes on above");
    assert_eq!(above("- a", 0), None);
}
