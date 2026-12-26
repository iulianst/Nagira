//! Typing and deleting in fenced code keep its lines in the quotes and items around it, and their indent.

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{
    Edited, Kept, Spot, backspace_at_start, delete, delete_at_end, delete_between, enter, insert,
    insert_on_row,
};
use nagira_markdown::{PIECE_LINES, Piece, PieceKind, Split, split};

/// What is done in the code.
#[derive(Clone, Copy, Debug)]
enum Act {
    Put(&'static str),
    Delete,
    Enter,
}

impl Act {
    /// The edit of `range`, which is in the code of `split`.
    fn edit(self, text: &str, split: &Split, range: ByteRange) -> Option<Edited> {
        let at = Spot {
            text,
            ending: dominant(text),
            split,
            piece: split.pieces.iter().position(is_fenced)?,
        };
        match self {
            Self::Put(new) => insert(at, range, new, &Kept::default()),
            Self::Delete => Some(delete(at, range, &Kept::default())),
            Self::Enter => enter(at, range.start),
        }
    }
}

const fn is_fenced(piece: &Piece) -> bool {
    matches!(piece.kind, PieceKind::Code(Some(_)))
}

/// Checks what an edit of the bytes from `start` to `end` of a text makes of it.
fn check(act: Act, before: &str, (start, end): (u32, u32), after: &str) {
    let edited = act.edit(before, &split(before), ByteRange::new(start, end));
    let made = edited.expect("an edit").made.apply(before);
    assert_eq!(made.as_deref(), Some(after), "{act:?} in {before:?}");
}

#[test]
fn code_stays_in_its_item() {
    check(
        Act::Delete,
        "- a\n\n  ```\n  x\n\n  yz\n  ```\n",
        (15, 19),
        "- a\n\n  ```\n  x\n  z\n  ```\n",
    );
    // Code by indent and HTML go over blank lines too.
    for (before, range, after) in [
        (
            "- a\n\n      x\n\n      yz\n",
            (13, 21),
            "- a\n\n      x\n      z\n",
        ),
        (
            "- <!--\n  x\n\n  yz\n  -->\n",
            (11, 15),
            "- <!--\n  x\n  z\n  -->\n",
        ),
    ] {
        let split = split(before);
        let at = Spot::find(before, dominant(before), &split, range.0).expect("a block");
        let edited = delete(at, ByteRange::new(range.0, range.1), &Kept::default());
        assert_eq!(edited.made.apply(before).as_deref(), Some(after));
    }
}

#[test]
fn text_typed_after_a_deletion_is_still_code() {
    // The first and the last line of a block have to keep their indent when they get blank: without it, the caret is out
    // of the code. A part of the tab that goes can be that indent.
    for (before, range, blank, after) in [
        (
            "> p\n> \n>     s\n>\n> \t\tc",
            (20, 22),
            "> p\n> \n>     s\n>\n> \t  ",
            "> p\n> \n>     s\n>\n> \t  b",
        ),
        (
            ">p\n>\n>    s\n>\n>    \tc\n>\n> q\n",
            (19, 21),
            ">p\n>\n>    s\n>\n>     \n>\n> q\n",
            ">p\n>\n>    s\n>\n>     b\n>\n> q\n",
        ),
        (
            "> p\n>\n> \t\tc\n>     d\n",
            (9, 11),
            "> p\n>\n> \t  \n>     d\n",
            "> p\n>\n> \t  b\n>     d\n",
        ),
        (
            ">p\n>\n>\t\tc\n>\n>     d\n",
            (7, 11),
            ">p\n>\n>\t  \n>     d\n",
            ">p\n>\n>\t  b\n>     d\n",
        ),
        (
            "p\n\n    x\n    y\n",
            (13, 14),
            "p\n\n    x\n    \n",
            "p\n\n    x\n    b\n",
        ),
        (
            "p\n\n    x\n    \n    y\n",
            (7, 13),
            "p\n\n    \n    y\n",
            "p\n\n    b\n    y\n",
        ),
        (
            "- ~~~\n  x\n\n  y",
            (10, 14),
            "- ~~~\n  x\n  ",
            "- ~~~\n  x\n  b",
        ),
        // The blank line that is the first one now has a tab that is partly in the indent, and what is typed there goes
        // before the caret.
        (
            ">     x\n>\t\t\n>     y\n",
            (6, 10),
            ">       \n>     y\n",
            ">     b  \n>     y\n",
        ),
        // Only the end of the item ends this HTML.
        ("- <pre>\n\n  y", (8, 12), "- <pre>\n  ", "- <pre>\n  b"),
        // The first line is code without the indent too, and gets it with the letter.
        ("- ~~~\n\n  y", (6, 10), "- ~~~\n", "- ~~~\n  b"),
        (
            "- -   p\n\n       ~~~\n \n       y",
            (21, 30),
            "- -   p\n\n       ~~~\n      ",
            "- -   p\n\n       ~~~\n      b",
        ),
        (
            "> - ~~~\n>\n>   y",
            (9, 15),
            "> - ~~~\n>   ",
            "> - ~~~\n>   b",
        ),
    ] {
        let ending = dominant(before);
        let old = split(before);
        let at = Spot::find(before, ending, &old, range.0).expect("a block");
        let edited = delete(at, ByteRange::new(range.0, range.1), &Kept::default());
        check_typed(before, &edited, blank, after);
    }
    // A line break in place of the first line leaves two blank ones, both above the code.
    let before = "    x\n\n    y\n";
    let pieces = split(before);
    let at = Spot::find(before, dominant(before), &pieces, 4).expect("a block");
    let edited = insert(at, ByteRange::new(4, 6), "\n", &Kept::default());
    let (blank, after) = ("    \n    \n    y\n", "    \n    b\n    y\n");
    check_typed(before, &edited.expect("an edit"), blank, after);
    // All above the code goes too. Right below text, the code needs a blank line.
    for (before, range, blank, after) in [
        (
            "p\n\n    x\n    y\n",
            (0, 8),
            "    \n    y\n",
            "    b\n    y\n",
        ),
        (
            "p\n***\n    x\n    y\n",
            (2, 11),
            "p\n    \n    y\n",
            "p\n    \n    b\n\n    y\n",
        ),
    ] {
        let range = ByteRange::new(range.0, range.1);
        let edited = delete_between(before, dominant(before), &split(before), range);
        check_typed(before, &edited.expect("an edit"), blank, after);
    }
}

/// Checks that `edited` leaves `blank` of a text, and that a `b` typed then gives `after`.
fn check_typed(before: &str, edited: &Edited, blank: &str, after: &str) {
    let text = edited.made.apply(before).expect("a text");
    assert_eq!(text, blank, "{before:?}");
    let (ending, new, caret) = (dominant(before), split(&text), edited.caret);
    let typed = match Spot::find(&text, ending, &new, caret) {
        Some(at) => insert(at, ByteRange::new(caret, caret), "b", &edited.kept),
        None => insert_on_row(&text, ending, &new, caret, "b", &edited.kept),
    };
    let made = typed.expect("an edit").made.apply(&text);
    assert_eq!(made.as_deref(), Some(after), "{before:?}");
}

#[test]
fn an_indent_is_kept_after_a_bare_quote_mark() {
    check(
        Act::Delete,
        "> ```\n>\n>   a\n> ```\n",
        (7, 10),
        "> ```\n>   a\n> ```\n",
    );
    check(
        Act::Put("x\n  b\n  c"),
        ">```\n>a\n>```\n",
        (7, 7),
        ">```\n>ax\n>   b\n>   c\n>```\n",
    );
    check(
        Act::Enter,
        ">```\n>a  b\n>```\n",
        (7, 7),
        ">```\n>a\n>   b\n>```\n",
    );
}

#[test]
fn an_indent_is_kept_in_a_fence_with_one() {
    check(
        Act::Put("  a"),
        "  ```\n\n  ```\n",
        (6, 6),
        "  ```\n    a\n  ```\n",
    );
    check(
        Act::Put(" "),
        ">  ~~~\n>\n>  ~~~\n",
        (8, 8),
        ">  ~~~\n>   \n>  ~~~\n",
    );
}

#[test]
fn the_first_line_of_code_gets_the_indent_of_its_fence() {
    check(
        Act::Put("a\nb"),
        "  ```\n  ```\n",
        (6, 6),
        "  ```\n  a\n  b\n  ```\n",
    );
}

#[test]
fn a_line_of_open_code_stays_in_its_quote_and_item() {
    check(Act::Enter, ">~~~\n", (5, 5), ">~~~\n>\n>");
    check(Act::Put("\nb"), "> ~~~\n", (6, 6), "> ~~~\n>\n> b");
    // On the last line, text without the indent would be out of the item.
    check(Act::Delete, "- ~~~\n  x\n\n  y", (10, 14), "- ~~~\n  x\n  ");
}

#[test]
fn a_line_that_reads_right_keeps_its_start() {
    check(
        Act::Put("b"),
        "> ```\n>x\n> ```\n",
        (8, 8),
        "> ```\n>xb\n> ```\n",
    );
    check(
        Act::Put("  a"),
        "> ```\n>\n> ```\n",
        (7, 7),
        "> ```\n>   a\n> ```\n",
    );
    check(
        Act::Put("a"),
        "  ```\n\n  ```\n",
        (6, 6),
        "  ```\na\n  ```\n",
    );
}

#[test]
fn code_right_below_an_item_stays_out_of_it() {
    // With two spaces before its `>`, the last line would go on with the quote in the item.
    let below = "- > p\n>     a\n  >     b\n";
    for (before, range, after) in [
        (below, (12, 22), "- > p\n>     b\n"),
        (
            "- > p\n\n>     a\n  >     b\n",
            (13, 23),
            "- > p\n\n>     b\n",
        ),
        (
            "- p\n\n> q\n>\n>     a\n  >     b\n",
            (5, 27),
            "- p\n\n>     b\n",
        ),
        // In one with less, nothing is written.
        ("p\n\n >     a\n>     b\n", (10, 18), "p\n\n>     b\n"),
        // The fence is in a quote, or its indent is too small to take it into the item, so its line needs none.
        (
            "- i\n\n> p\n>\n>   ```\n> x\n>   ```\n",
            (7, 20),
            "- i\n\n>   ```\n> x\n>   ```\n",
        ),
        (
            "- p\n\nq\n\n ~~~\nx\ny\n ~~~\n",
            (5, 15),
            "- p\n\n ~~~\ny\n ~~~\n",
        ),
    ] {
        let range = ByteRange::new(range.0, range.1);
        let edited = delete_between(before, dominant(before), &split(before), range);
        let made = edited.expect("an edit").made.apply(before);
        assert_eq!(made.as_deref(), Some(after), "{before:?}");
    }
}

#[test]
fn an_indent_is_kept_when_all_above_the_code_goes() {
    for (before, after) in [
        (
            "> «a\n>\n> ```\n>\n»>   c\n> ```\n",
            "> ```\n>   c\n> ```\n",
        ),
        ("«a\n\n  ```\n\n»    c\n  ```\n", "  ```\n    c\n  ```\n"),
        // Without the indent, the blank line with the caret would be out of the code.
        ("«a\n\n> \t\tc»\n> \t\td\n", "> \t  \n> \t\td\n"),
    ] {
        let start = before.find('«').expect("a start");
        let text = before.replacen('«', "", 1);
        let end = text.find('»').expect("an end");
        let text = text.replacen('»', "", 1);
        let range = ByteRange::new(start as u32, end as u32);
        let edited = delete_between(&text, dominant(&text), &split(&text), range);
        let made = edited.expect("an edit").made.apply(&text);
        assert_eq!(made.as_deref(), Some(after), "{before:?}");
    }
}

#[test]
fn a_line_without_the_indent_of_its_fence_stays_in_an_item() {
    for (before, after) in [
        // The indent of the fence is the gap of the marker now.
        (
            "- «p\n\n   ```\n   a\n  »b\n   ```\n",
            "-  ```\n   b\n   ```\n",
        ),
        ("- «a\n\n   ~~~\n\n  »x\n   ~~~\n", "-  ~~~\n   x\n   ~~~\n"),
        // The space after a `>` is not the indent.
        (
            "- >«p\n  >\n  >  ```\n  >  »x\n  >  ```\n",
            "- >  ```\n  >  x\n  >  ```\n",
        ),
        // The indent of the fence is enough for the item above, which goes on with it now.
        (
            "- p\n\n«q\n\n  ```\n  a\n»b\n  ```\n",
            "- p\n\n  ```\n  b\n  ```\n",
        ),
        // No item is near, so the line keeps its start.
        ("«p\n\n  ```\n  a\n»b\n  ```\n", "  ```\nb\n  ```\n"),
    ] {
        let start = before.find('«').expect("a start");
        let text = before.replacen('«', "", 1);
        let end = text.find('»').expect("an end");
        let text = text.replacen('»', "", 1);
        let range = ByteRange::new(start as u32, end as u32);
        let edited = delete_between(&text, dominant(&text), &split(&text), range);
        let made = edited.expect("an edit").made.apply(&text);
        assert_eq!(made.as_deref(), Some(after), "{before:?}");
    }
}

#[test]
fn an_indent_is_kept_where_long_code_is_cut() {
    let above = "> ```\n".to_owned() + &"> x\n".repeat(PIECE_LINES - 1);
    let text = above.clone() + ">\n>   a\n> ```\n";
    let split = split(&text);
    let at = Spot {
        text: &text,
        ending: dominant(&text),
        split: &split,
        piece: 1,
    };
    let edited = backspace_at_start(at, None).expect("an edit");
    let made = edited.made.apply(&text);
    assert_eq!(made, Some(above + ">   a\n> ```\n"));
}

#[test]
fn text_typed_on_a_blank_line_where_long_code_is_cut_is_code() {
    let above = "- ```\n".to_owned() + &"  x\n".repeat(PIECE_LINES);
    let text = above.clone() + "  c\n\n  ```\n";
    let ending = dominant(&text);
    let old = split(&text);
    let start = above.len() as u32 + 2;
    let at = Spot::find(&text, ending, &old, start).expect("a block");
    let edited = delete(at, ByteRange::new(start, start + 2), &Kept::default());
    let blank = edited.made.apply(&text).expect("a text");
    assert_eq!(blank, above.clone() + "\n  ```\n");
    let (new, caret) = (split(&blank), edited.caret);
    let at = Spot::find(&blank, ending, &new, caret).expect("the code");
    let typed = insert(at, ByteRange::new(caret, caret), "b", &edited.kept);
    let made = typed.expect("an edit").made.apply(&blank);
    assert_eq!(made, Some(above + "  b\n  ```\n"));
}

#[test]
fn a_tab_that_is_partly_indent_stays_one() {
    for (before, (start, end), after) in [
        (
            ">p\n>\n>```\n>x\n>\tc\n>```\n",
            (1, 14),
            ">```\n>\tc\n>```\n",
        ),
        (
            "p\n\n  ```\nx\n\tc\n  ```\n",
            (0, 11),
            "  ```\n\tc\n  ```\n",
        ),
        // Behind the marker, the tab is as much of the indent as it was.
        ("- p\n  \n\t  x", (2, 10), "- \t  x"),
    ] {
        let range = ByteRange::new(start, end);
        let edited = delete_between(before, dominant(before), &split(before), range);
        let made = edited.expect("an edit").made.apply(before);
        assert_eq!(made.as_deref(), Some(after), "{before:?}");
    }
    // Behind the space that a new line gets, the tab would be another part of the code.
    check(
        Act::Enter,
        "> ```\n>\tc\n> ```\n",
        (7, 7),
        "> ```\n>\n>\tc\n> ```\n",
    );
    let above = "> ```\n".to_owned() + &"> x\n".repeat(PIECE_LINES - 1);
    for ending in ["\n", "\r\n", "\r"] {
        let [above, line] = [&above, ">\n>\tc\n> ```\n"].map(|text| text.replace('\n', ending));
        let text = above.clone() + &line;
        let split = split(&text);
        let at = |piece| Spot {
            text: &text,
            ending: dominant(&text),
            split: &split,
            piece,
        };
        let after = above + &line[1 + ending.len()..];
        for edited in [backspace_at_start(at(1), None), delete_at_end(at(0), None)] {
            let made = edited.expect("an edit").made.apply(&text);
            assert_eq!(made.as_ref(), Some(&after), "{ending:?}");
        }
    }
}

#[test]
fn a_line_below_open_code_is_not_pulled_into_it() {
    for (act, before, at, after) in [
        (Act::Put("b"), "- ```\n>\n", 6, "- ```\n  b\n>\n"),
        (Act::Put("b"), "- ```\n> q\n", 6, "- ```\n  b\n> q\n"),
        (Act::Enter, "- ```\n>\n", 6, "- ```\n\n  \n>\n"),
        (Act::Enter, "- > ```\n>\n", 8, "- > ```\n  >\n  > \n>\n"),
    ] {
        check(act, before, (at, at), after);
    }
}

#[test]
fn a_line_without_the_quote_marks_of_open_code_stays_below_it() {
    for (act, before, at, after) in [
        (
            Act::Put("b"),
            ">   >   ~~~\n>   \n>   q\n",
            12,
            ">   >   ~~~\n>   >   b\n>   \n>   q\n",
        ),
        (
            Act::Put("b"),
            ">> ~~~\n>\n>> m\n",
            7,
            ">> ~~~\n>> b\n>\n>> m\n",
        ),
        (Act::Enter, ">> ~~~\n>\n>> m\n", 6, ">> ~~~\n>> \n>\n>> m\n"),
    ] {
        check(act, before, (at, at), after);
    }
}

#[test]
fn enter_behind_an_open_fence_goes_into_the_code() {
    let text = ">-   ~~~\n>";
    let edited = Act::Enter.edit(text, &split(text), ByteRange::new(8, 8));
    let edited = edited.expect("an edit");
    assert_eq!(edited.made.apply(text).as_deref(), Some(text));
    let place = (edited.caret, edited.caret);
    check(Act::Put("b"), text, place, ">-   ~~~\n>     b");
}

#[test]
fn a_blank_line_gets_no_indent_with_enter() {
    check(Act::Enter, "- ```\n  ```\n", (6, 6), "- ```\n\n  \n  ```\n");
}

#[test]
fn the_closing_fence_of_code_without_lines_is_not_code() {
    // The caret is behind that fence right after it was typed.
    for (act, before, range, after) in [
        (Act::Delete, "```\n```", (6, 7), "```\n``"),
        (Act::Delete, "```\n```\n", (4, 5), "```\n``\n"),
        (Act::Put("`"), "```\n```", (7, 7), "```\n````"),
        (Act::Put("x"), "> ```\n> ```\n", (11, 11), "> ```\n> ```x\n"),
        (
            Act::Delete,
            "- ~~~\r\n  ~~~\r\n",
            (11, 12),
            "- ~~~\r\n  ~~\r\n",
        ),
    ] {
        check(act, before, range, after);
    }
}
