//! Formulas with text put beside them.

use super::keys::Key::{Backspace, Delete};
use super::keys::presses;
use super::*;
use crate::inline::{InlineKind, inlines};
use crate::table::Grid;

/// The TeX of the formulas of `text`.
fn formulas(text: &str) -> Vec<String> {
    let split = split(text);
    let inlines = |piece| inlines(text, piece, &split.definitions);
    let formulas = split.pieces.iter().flat_map(inlines);
    let formulas = formulas.filter_map(|inline| match inline.kind {
        InlineKind::Math { tex, .. } => Some(tex),
        _ => None,
    });
    formulas.collect()
}

#[test]
fn signs_change_beside_text() {
    types("$x$|", "s", "$`x`$s|");
    types("$x$|", ",", "$x$,|");
    types("|$x$", "a", "a|$`x`$");
    types("|$x$", "\\", "\\\\|$x$");
    types("**$x$|**", "s", "**$`x`$s|**");
    types("$$a$$|", "$", "$`a`$$|");
    types("> $$\n> x\n> $$|", "s", "> $$\n> x\n> $$s|");
    types("a |**$x$** b", "y", "a **y|$`x`$** b");
    types("[b](u)|$x$", "y", "[b](u)y|$`x`$");
    deletes("$x$ |$y$", " ", "$`x`$|$`y`$");
    deletes("a |$x$", " ", "a|$`x`$");
    presses(Backspace, "$$a$$\n\n|$$b$$", "$`a`$|$`b`$");
    presses(Delete, "a|\n\n$x$ b", "a|$`x`$ b");
}

#[test]
fn a_typed_backslash_escapes_no_dollar() {
    types("a|$b", "\\x", "a\\\\x|$b");
    types("$x$ a|$b", "\\x", "$x$ a\\\\x|$b");
    types("a |$$x$$", "\\", "a \\\\|$$x$$");
    types("$x$|*b", "\\x", "$x$\\\\x|*b");
    types("[a|$b](u)", "\\x", "[a\\\\x|$b](u)");
}

#[test]
fn a_line_break_behind_a_lone_cr_stays_one() {
    let joins = |text: &str, wanted: &str| {
        let at = text.find('|').unwrap();
        let text = text.replace('|', "");
        let split = split(&text);
        let spot = Spot {
            text: &text,
            ending: LineEnding::Lf,
            split: &split,
            piece: split
                .pieces
                .iter()
                .position(|piece| piece.content.start as usize == at)
                .unwrap(),
        };
        let edited = backspace_at_start(spot, None).unwrap();
        let (made, caret) = edited.made.apart_at(&text, edited.caret);
        let mut after = made.apply(&text).unwrap();
        after.insert(caret as usize, '|');
        assert_eq!(after, wanted, "{text:?}");
    };
    joins("a\r- |$x$\nb\n", "a\r\r\n|$x$\nb\n");
    joins("$x$\r- |b\nc\n", "$x$\r\r\n|b\nc\n");
    joins("a\r# |$x$\nb\n", "a\r\r\n|$x$\n\nb\n");
}

#[test]
fn a_later_formula_does_not_take_what_is_typed() {
    let half = |letter: &str| format!("$\\frac{{{letter}}}{{2}}$");
    let (a, b, a_ticks) = (half("a"), half("b"), "$`\\frac{a}{2}`$");
    types(
        &format!("see {a}| now and {b}"),
        "is",
        &format!("see {a_ticks}is| now and {b}"),
    );
    types(
        &format!("see {a}| now and ({b})"),
        "is",
        &format!("see {a_ticks}is| now and ({b})"),
    );
    types(
        &format!("**see {a}| now** and **{b}**"),
        "is",
        &format!("**see {a_ticks}is| now** and **{b}**"),
    );
    types(
        "> - $5 and $a$| or $b$, $6",
        "is",
        "> - $5 and $`a`$is| or $b$, $6",
    );
}

#[test]
fn a_formula_made_out_of_text_can_be_text_again() {
    types("$5-|", "$10", "$5-$10|");
    types("**$5-|**", "$10", "**$5-$10|**");
    types("$HOME/|", "$USER", "$HOME/$USER|");
    types("|", "$5-$10", "$5-$10|");
    types("|", "$5-$, or", "$5-$, or|");
    // One that text around it became has the caret within it.
    check(
        "$5 $$y$$|6$",
        |page| {
            page.delete("$$y$$");
            assert!(page.put("s"));
        },
        "$5 s|6$",
    );
    // One that was there before does not.
    check(
        "$5-|",
        |page| {
            assert!(page.put("$"));
            page.move_away_and_back();
            assert!(page.put("1"));
        },
        "$`5-`$1|",
    );
}

#[test]
fn both_formulas_on_the_sides_of_a_selection_stay() {
    const WRITTEN: [&str; 7] = [
        "$x$",
        "$$x$$",
        "$$\nx\n$$",
        "$`x`$",
        "$``x`y``$",
        "$` x `$",
        "$x\ny$",
    ];
    for first in WRITTEN {
        for second in WRITTEN {
            for between in [" ", " a ", "\n", "\n\n", "\n\nb\n\n"] {
                let text = [first, between, second].concat();
                let was = formulas(&text);
                assert_eq!(was.len(), 2, "{text:?}");
                let split = split(&text);
                let start = first.len() as u32;
                let range = ByteRange::new(start, start + between.len() as u32);
                let edited = if split.pieces.len() == 1 {
                    let spot = Spot {
                        text: &text,
                        ending: LineEnding::Lf,
                        split: &split,
                        piece: 0,
                    };
                    delete(spot, range, &Kept::default())
                } else {
                    delete_between(&text, LineEnding::Lf, &split, range).expect("text goes")
                };
                let after = edited.made.apply(&text).expect("the range fits");
                assert_eq!(formulas(&after), was, "{after:?} from {text:?}");
                let (before, behind) = after.split_at(edited.caret as usize);
                assert!(
                    before.ends_with('$') && behind.starts_with('$'),
                    "the caret is at {} of {after:?}",
                    edited.caret
                );
            }
        }
    }
}

#[test]
fn bold_text_that_starts_with_a_dollar_stays_bold() {
    deletes("x |**$5** y", " ", "x|$**5** y");
    deletes("x |_$5_ y", " ", "x|$_5_ y");
}

#[test]
fn a_formula_of_the_block_below_stays_one() {
    presses(Delete, ">$|\n\n$5\n>$$x$$", ">$|$5\n>$`x`$");
    // The first line is a heading then, and its backtick is apart from the others.
    deletes("|a# `\n`$`b`$", "a", "|# `\n`$``b``$");
}

#[test]
fn text_within_a_row_of_backticks_leaves_the_formula_beside_it() {
    types("$x$``|``$", "s", "$`x`$``s|``$");
}

#[test]
fn a_cell_that_starts_with_backticks_is_no_code_block() {
    let text = "| a |\n|---|\n| ``` $x$ a |";
    let split = split(text);
    let caret = text.len() as u32 - 2;
    let spot = Spot::find(text, LineEnding::Lf, &split, caret).expect("the table is there");
    let grid = Grid::of(text, spot.piece()).expect("it is a table");
    let cell = CellSpot::new(spot, &grid, grid.cell_at(caret).expect("a cell is there"));
    let edited = cell.insert(ByteRange::new(caret, caret), "b", &Kept::default());
    let after = edited.and_then(|edited| edited.made.apply(text));
    assert_eq!(after.as_deref(), Some("| a |\n|---|\n| ``` $x$ ab |"));
}

#[test]
fn a_sign_alone_on_a_line_of_a_quote_does_not_keep_the_text_from_being_bold() {
    let text = "> a `c` $$\n> x\n> $$";
    let range = ByteRange::new(2, 3);
    let made = set_format(text, &split(text), range, Format::Strong).expect("it has a form");
    let after = made.edited.made.apply(text);
    assert_eq!(after.as_deref(), Some("> **a** `c` $$\n> x\n> $$"));
    let made = set_link(text, LineEnding::Lf, &split(text), range, "a", "u").expect("so has this");
    let after = made.edited.made.apply(text);
    assert_eq!(after.as_deref(), Some("> [a](u) `c` $$\n> x\n> $$"));
}

#[test]
fn a_formula_can_be_bold() {
    let bold = |text: &str, start, end| {
        let made = set_format(
            text,
            &split(text),
            ByteRange::new(start, end),
            Format::Strong,
        )?;
        made.edited.made.apply(text)
    };
    assert_eq!(bold("$x$", 0, 3).as_deref(), Some("**$x$**"));
    assert_eq!(bold("**$x$**", 2, 5).as_deref(), Some("$x$"));
    // Marks beside a letter do not work with a sign inside them.
    assert_eq!(bold("f($x$) b", 1, 6).as_deref(), Some("f(**$x$**) b"));
    assert_eq!(bold("[$x$]s b", 0, 5).as_deref(), Some("[**$x$**]s b"));
    assert_eq!(bold("a-$`x`$s", 0, 7).as_deref(), Some("**a**-$`x`$s"));
}

#[test]
fn inline_code_beside_a_formula_leaves_it() {
    let text = "b $x$ $5";
    let range = ByteRange::new(0, 7);
    let made = set_format(text, &split(text), range, Format::Code).expect("the text has a form");
    let after = made.edited.made.apply(text);
    assert_eq!(after.as_deref(), Some("`b` $x$ `$`5"));
}

#[test]
fn a_comment_in_a_formula_keeps_a_block_from_being_one_line() {
    let heading = |text: &str| {
        let split = split(text);
        let made = set_block(
            text,
            LineEnding::Lf,
            &split,
            ByteRange::new(0, 0),
            BlockType::Heading(3),
        );
        made.and_then(|made| made.edited.made.apply(text))
    };
    assert_eq!(heading("$a % c\nb$"), None);
    assert_eq!(heading("$a \\% c\nb$").as_deref(), Some("### $a \\% c b$"));
    assert_eq!(heading("$a\nb % c$").as_deref(), Some("### $a b % c$"));
}

#[test]
fn text_that_makes_a_formula_with_the_block_above_can_be_text_again() {
    let mut page = Page::new("> $5 \n> $x$|* 6$");
    page.delete("$x$");
    assert!(page.put("s"));
    assert!(page.put("s"));
    assert_eq!(page.shown(), "> $5 \n> ss|* 6$");
}

#[test]
fn all_formulas_in_backticks_can_change_for_one_sign() {
    types(
        "use `c`| $`a`$ and $`b`$",
        "`",
        "use `c``| $```a```$ and $```b```$",
    );
    types(
        "use | y `` $`a`$ and $`b`$",
        "`",
        "use `| y `` $```a```$ and $```b```$",
    );
    presses(
        Backspace,
        "use `c\n\n|`` $`a`$ and $`b`$",
        "use `c|`` $```a```$ and $```b```$",
    );
    // The spaces that are not read stay.
    types("x |$` a `$", "`", "x `|$`` a ``$");
}

#[test]
fn html_that_becomes_text_leaves_the_formula_below() {
    types("> <d|iv>\n$`x`$", "`", "> <d`|iv>\n$``x``$");
}

#[test]
fn a_paragraph_right_below_a_definition_can_be_indented() {
    types(
        "[a]: u\n    see $y$|\nmore",
        "s",
        "[a]: u\n    see $`y`$s|\nmore",
    );
    types(
        "[a]: u\n\tsee $y$|\nmore",
        "s",
        "[a]: u\n\tsee $`y`$s|\nmore",
    );
    types(
        "> [a]: u\n>     see $y$|\n> more",
        "s",
        "> [a]: u\n>     see $`y`$s|\n> more",
    );
    types(
        "- [a]: u\n      see $y$|\n  more",
        "s",
        "- [a]: u\n      see $`y`$s|\n  more",
    );
}

#[test]
fn an_indented_line_right_below_a_definition_can_be_in_quotes_or_a_heading() {
    types(
        "[a]: u \"t\"\n    \"see $y$|\"\nmore",
        "s",
        "[a]: u \"t\"\n    \"see $`y`$s|\"\nmore",
    );
    types(
        "[a]: u\n    see $y$|\n===",
        "s",
        "[a]: u\n    see $`y`$s|\n===",
    );
    types("[a]: u\n<b>\n|$a\nb$", "s", "[a]: u\n<b>\ns|$`a\nb`$");
}

#[test]
fn a_definition_that_becomes_text_leaves_the_formula_below() {
    let presses = |text: &str, range: (u32, u32), new: &str| {
        let split = split(text);
        let range = ByteRange::new(range.0, range.1);
        let spot = Spot::find(text, LineEnding::Lf, &split, range.start)?;
        let edited = match new {
            "" => delete(spot, range, &Kept::default()),
            new => insert(spot, range, new, &Kept::default())?,
        };
        edited.made.apply(text)
    };
    let after = presses("[a]: u\nsee $`x`$", (4, 4), "`");
    assert_eq!(after.as_deref(), Some("[a]:` u\nsee $``x``$"));
    let after = presses("[a]: u \"`\"\nsee $`x`$", (9, 10), "");
    assert_eq!(after.as_deref(), Some("[a]: u \"`\nsee $``x``$"));
}

#[test]
fn a_definition_that_an_edit_makes_leaves_the_formula_below() {
    deletes(
        "[a $x$]|$y$: $`a\nb`$$`x`$",
        "$y$",
        "[a $x$]|: $`a\nb`$$``x``$",
    );
}

#[test]
fn a_row_of_backticks_does_no_harm_to_other_formulas() {
    types(
        "$$\nx\n$$\n- $``a`b``$| $``a`b``$ $``a`b``$",
        "`",
        "$$\nx\n$$\n- $``a`b``$`| $``a`b``$ $```a`b```$",
    );
}

#[test]
fn a_table_that_an_edit_makes_keeps_the_formulas() {
    let text = "- [ ] | a |$x$`$`x`$ |\n  |---|---|\n  | $x$`$`x`$ |\n  | b | $x$`$`x`$ |";
    let mut page = Page::new(&format!("{text}|"));
    page.edit(|at, kept| Some(delete(at, ByteRange::new(10, 11), kept)));
    assert_eq!(
        page.text,
        "- [ ] | a $x$`$`x`$ |\n  |---|---|\n  | $x$`$``x``$ |\n  | b | $x$`$`x`$ |"
    );
}

#[test]
fn a_currency_sign_below_that_an_edit_moves_stays() {
    presses(
        Delete,
        "$x$ a|\n\n- b\n\n  5 ¤\n\n  d",
        "$x$ a|b\n\n5 ¤\n\nd",
    );
    presses(
        Backspace,
        "$x$ a\n\n- |b\n\n  5 ¤\n\n  d",
        "$x$ a\n\n|b\n\n5 ¤\n\nd",
    );
}

#[test]
fn a_private_character_below_that_an_edit_moves_stays() {
    presses(
        Delete,
        "$x$ a|\n\n- b\n\n  5 \u{e000}\u{e001} \u{a2}\n\n  d",
        "$x$ a|b\n\n5 \u{e000}\u{e001} \u{a2}\n\nd",
    );
}

#[test]
fn a_formula_below_that_an_edit_moves_keeps_its_own_signs() {
    let text = "# $$x$$\n\n- [ ] ~~~ b\n\n  $``a`b``$\n  ~~~";
    let gone = ByteRange::new(2, text.find("\n\n  $").expect("it is there") as u32);
    let made = delete_between(text, LineEnding::Lf, &split(text), gone);
    let after = made
        .and_then(|made| made.made.apply(text))
        .unwrap_or_default();
    assert!(after.contains("$``a`b``$"), "{after:?}");
}

#[test]
fn text_that_takes_in_the_blocks_below_leaves_their_formulas() {
    // Without the HTML the definition goes on with the quote.
    let text = "$x$ a\n> <b>\n> $x$$$\n> x\n> $$\n[b]: u\n    [$x$]$$x$$a$x$a";
    let start = text.find("<b>").expect("it is there") as u32;
    let split = split(text);
    let made = delete_between(
        text,
        LineEnding::Lf,
        &split,
        ByteRange::new(start, start + 6),
    );
    let after = made
        .and_then(|made| made.made.apply(text))
        .expect("it goes");
    assert_eq!(formulas(&after).len(), formulas(text).len(), "{after:?}");
}
