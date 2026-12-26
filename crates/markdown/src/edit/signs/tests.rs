use nagira_core::newline::{LineEnding, dominant};

use super::*;
use crate::edit::Spot;
use crate::pieces::{Definitions, Split, split};
use crate::table::CellText;
use nagira_core::ByteRange;

mod document;
mod random;

const D: Signs = Signs::Dollar;
const DD: Signs = Signs::Dollars;

/// What [`choose`] makes of `tex` at the `¦` of `shown`, where `now` is. `edited` are the lines that were edited, or all
/// if there is none.
fn choice(shown: &str, now: &str, first: Signs, tex: &str, edited: &[usize]) -> Choice {
    with_around(shown, now, |around| {
        let mut tex = Tex::new(tex, around.at.ending, &around.prefix(), tex.len());
        for (at, line) in tex.lines.iter_mut().enumerate() {
            line.is_edited = edited.is_empty() || edited.contains(&at);
        }
        choose(around, first, tex, None)
    })
}

/// What `ask` says of the place at the `¦` of `shown`, where `now` is.
fn with_around<T>(shown: &str, now: &str, ask: impl FnOnce(&Around<'_>) -> T) -> T {
    let at = shown.find('¦').expect("the place is marked");
    let text = shown.replace('¦', now);
    let split = split(&text);
    let starts = |piece: &crate::Piece| piece.range.start as usize <= at;
    let around = Around {
        at: Spot {
            text: &text,
            ending: dominant(&text),
            split: &split,
            piece: split.pieces.partition_point(starts) - 1,
        },
        place: at..at + now.len(),
    };
    ask(&around)
}

/// The source that is written in the place of a comma, or what is said instead.
fn written(shown: &str, first: Signs, tex: &str, edited: &[usize]) -> String {
    written_for(shown, ",", first, tex, edited)
}

/// The source that is written in the place of `now`, or what is said instead.
fn written_for(shown: &str, now: &str, first: Signs, tex: &str, edited: &[usize]) -> String {
    match choice(shown, now, first, tex, edited) {
        Choice::Written(form) => form.source,
        other => format!("{other:?}"),
    }
}

#[test]
fn the_first_form_that_works() {
    let table: &[(&str, Signs, &str, &[usize], &str)] = &[
        ("¦", D, "x", &[], "$x$"),
        ("¦s", D, "x", &[], "$`x`$"),
        ("a¦", D, "x", &[], "$`x`$"),
        ("5 ¦0", D, "x", &[], "$`x`$"),
        ("# ¦s", D, "x", &[], "$`x`$"),
        ("**¦s**", D, "x", &[], "$`x`$"),
        ("[¦s](u)", D, "x", &[], "$`x`$"),
        ("**¦**", D, "x", &[], "$x$"),
        ("$`x`$¦", D, "y", &[], "$`y`$"),
        ("$x$¦", D, "y", &[], "None"),
        ("a ` b ¦s", D, "x", &[], "$``x``$"),
        ("¦s", D, "`", &[], "$`` ` ``$"),
        ("¦", D, "a + b ", &[], "$a + b$"),
        ("¦", D, "a\\", &[], "$a$"),
        ("¦", D, "a\\ ", &[], "$`a\\ `$"),
        ("¦", D, "\\text{$x$}", &[], "$`\\text{$x$}`$"),
        ("(¦)", DD, "f[a](", &[], "$`f[a](`$"),
        ("(¦)", DD, "f[a](b)", &[], "$$f[a](b)$$"),
        ("¦$", DD, "a", &[], "$`a`$"),
        ("¦$`b`$", DD, "a", &[], "$`a`$"),
        ("¦", DD, "\\text{$x$", &[], "$$\\text{$x$$"),
        ("¦", D, "a\n+b", &[1], "$a\n+b$"),
        ("¦", D, "a\n+ b", &[1], "$a + b$"),
        ("¦", DD, "\na\n- b\n", &[2], "$$\na - b\n$$"),
        ("¦", DD, "\na\n=\nc\n", &[2], "$$\na =\nc\n$$"),
        ("¦", DD, "\n- a\n", &[1], "$$ - a\n$$"),
        ("¦", DD, "\na\n\nb\n", &[2], "$$\na\nb\n$$"),
        ("¦", DD, "\na\n\n", &[2], "$$\na\n$$"),
        ("¦", DD, "\n \n\na\n", &[1], "$$\na\n$$"),
        ("¦", DD, "a\n\n", &[1], "$$a\n$$"),
        ("¦", DD, "\na % c\n\n", &[2], "$$\na % c\n$$"),
        ("- ¦", DD, "\na\n\n", &[2], "$$\n  a\n  $$"),
        ("¦", DD, "\na\n- b\n\n", &[2, 3], "$$\na - b\n$$"),
        ("¦", DD, "\na\n- b\n\nc\n", &[2, 3], "$$\na - b\nc\n$$"),
        ("¦", DD, "a\n- b\n", &[1, 2], "$$a - b\n$$"),
        ("¦", DD, "a\n- b % n\n", &[1, 2], "$$a - b % n\n$$"),
        ("¦", DD, "\n\n- b\na\n", &[1], "$$ - b\na\n$$"),
        ("- a\n  ¦", D, "x\n1. y", &[1], "$x 1. y$"),
        ("- a\n¦", DD, "x\n2. y", &[1], "$$x 2. y$$"),
        ("(¦)", DD, " f[a](\n", &[2], "$` f[a](\n`$"),
        ("> (¦)", DD, " f[a](\n", &[2], "$` f[a](\n> `$"),
        ("- (¦)", DD, " f[a](\n", &[2], "$` f[a](\n  `$"),
        ("¦", DD, "\na % c\n+ b\n", &[2], "None"),
        ("a ` b ¦", D, "\\text{`c'}", &[], "None"),
        ("\\¦", D, "x", &[], "None"),
        ("¦", D, " ", &[], "Empty"),
        ("¦", DD, "\n\n", &[], "Empty"),
    ];
    for (shown, first, tex, edited, wanted) in table {
        let written = written(shown, *first, tex, edited);
        assert_eq!(written, *wanted, "{first:?} {tex:?} in {shown:?}");
    }
}

/// The lines of `tex` below `prefix`, with the caret at its `^`. The lines `edited` were edited.
fn lines(tex: &str, prefix: &str, edited: &[usize]) -> Tex {
    let caret = tex.find('^').expect("the caret is marked");
    let mut tex = Tex::new(&tex.replacen('^', "", 1), LineEnding::Lf, prefix, caret);
    for (at, line) in tex.lines.iter_mut().enumerate() {
        line.is_edited = edited.contains(&at);
    }
    tex
}

/// The text of `tex` with its caret.
fn shown(tex: &Tex) -> String {
    let mut tex = tex.clone();
    let (line, byte) = tex.caret;
    tex.lines[line].text.insert(byte, '^');
    tex.text()
}

#[test]
fn the_caret_stays_with_its_text() {
    let cases = [
        ("a ^", D, "a^"),
        (" ^a", D, "^a"),
        ("^ a", D, "^a"),
        ("  a^b ", D, "a^b"),
        ("a\\^", D, "a^"),
        ("a\\ ^ ", D, "a\\ ^"),
        ("a\n^", D, "a^"),
        ("a\n \t^\nb", D, "a^\nb"),
        ("\n^\na", D, "^a"),
        ("^\n\na\n", D, "^a"),
        ("a\nb^\n", D, "a\nb^"),
        ("\na\n^\nb\n", DD, "\na^\nb\n"),
        ("\na\n^\n", DD, "\na^\n"),
        ("\na\n^", DD, "\na\n^"),
        ("\n^\na\n", DD, "^\na\n"),
        ("\na\\^\n", DD, "\na^\n"),
        ("\na\n$^\n", DD, "\na^\n"),
        ("\na\n\\^\n", DD, "\na^\n"),
        ("a$\\^", DD, "a^"),
        ("a\\$^", DD, "a\\$^"),
        (" a ^", Signs::Ticks(1), " a ^"),
    ];
    for (tex, signs, wanted) in cases {
        let left = lines(tex, "", &[]).without_empty_lines(signs);
        assert_eq!(
            shown(&left.without_waiting(signs)),
            wanted,
            "{signs:?} {tex:?}"
        );
    }
}

/// TeX, its edited lines, and what comes of it when they are joined with what is before them, and on both sides.
type Joining = (
    &'static str,
    &'static [usize],
    Option<&'static str>,
    Option<&'static str>,
);

#[test]
fn a_line_is_joined_with_the_ones_beside_it() {
    let cases: [Joining; 10] = [
        ("a\n+ b^\nc", &[1], Some("a + b^\nc"), Some("a + b^ c")),
        ("a\n \t+ ^b", &[1], Some("a + ^b"), Some("a + ^b")),
        ("a\n ^ + b", &[1], Some("a ^+ b"), Some("a ^+ b")),
        ("^a\nb\nc", &[1, 2], Some("^a b c"), Some("^a b c")),
        ("a^\nb\nc", &[0], None, Some("a^ b\nc")),
        ("a\nb\nc^", &[2], Some("a\nb c^"), Some("a\nb c^")),
        ("a % c\n+ b^", &[1], None, None),
        (
            "a \\% c\n+ b^",
            &[1],
            Some("a \\% c + b^"),
            Some("a \\% c + b^"),
        ),
        ("a \\\\% c\n+ b^", &[1], None, None),
        ("a\nb % c\nd^", &[1, 2], None, None),
    ];
    for (tex, edited, before, around) in cases {
        let tex = lines(tex, "", edited);
        let joined = |with_next| tex.joined(with_next).map(|joined| shown(&joined));
        assert_eq!(joined(false).as_deref(), before, "{tex:?}");
        assert_eq!(joined(true).as_deref(), around, "{tex:?}");
    }
}

#[test]
fn a_form_has_the_caret_and_spaces_that_it_needs() {
    let cases = [
        ("x^", D, None, "$x^$"),
        ("x\n^y", D, None, "$x\n> ^y$"),
        ("x^", DD, None, "$$x^$$"),
        ("x^", Signs::Ticks(2), None, "$``x^``$"),
        ("^`", Signs::Ticks(2), None, "$`` ^` ``$"),
        (" x^ ", Signs::Ticks(1), None, "$`  x^  `$"),
        (" x^", Signs::Ticks(1), None, "$` x^`$"),
        ("x^", Signs::Ticks(1), Some(1), "$` x^ `$"),
        ("x^", Signs::Ticks(1), Some(2), "$`x^`$"),
        ("x^", D, Some(1), "$x^$"),
        (" x^\n", Signs::Ticks(1), None, "$` x^\n> `$"),
        ("x^\n", Signs::Ticks(1), Some(1), "$`x^\n> `$"),
        ("\nx^", Signs::Ticks(1), Some(1), "$` \n> x^ `$"),
        ("\nx^\n", Signs::Ticks(1), Some(1), "$`\n> x^\n> `$"),
    ];
    for (tex, signs, padded, wanted) in cases {
        let form = Form::new(signs, lines(tex, "> ", &[]), padded);
        let mut source = form.source;
        source.insert(form.caret, '^');
        assert_eq!(source, wanted, "{signs:?} {tex:?}");
    }
}

#[test]
fn lines_keep_what_they_start_with() {
    for ending in ["\n", "\r\n", "\r"] {
        let cases = [
            ("> a\n> ¦", "x\ny", "$x\n> y$"),
            ("- a\n\n  ¦", "x\ny", "$x\n  y$"),
            ("> - ¦\n", "x\ny", "$x\n>   y$"),
            (">a\n>¦", "x\ny", "$x\n>y$"),
        ];
        for (text, tex, wanted) in cases {
            let written = written(&text.replace('\n', ending), D, tex, &[0]);
            assert_eq!(written, wanted.replace('\n', ending), "in {text:?}");
        }
    }
}

#[test]
fn a_formula_that_keeps_other_signs_apart_can_be_edited() {
    let cases = [
        ("Revenue ($) is ¦ and cost ($) is $c q$.", "$x$", D),
        ("It costs $5 for ¦ units, or 6$.", "$x$", D),
        ("It costs $5 for ¦ units, or 6$.", "$$x$$", DD),
        ("from $5 (¦) to 6$", "$x$", D),
        ("$HOME is ¦, not HOME$ or", "$x$", D),
        ("$5 is ¦, 6$ is no", "$`x`$", Signs::Ticks(1)),
        ("# ($) ¦ ($)", "$x$", D),
        // With a comma these are a code fence and a table.
        ("```¦\n===", "$`x`$", Signs::Ticks(1)),
        ("¦\n- |", "$$\nx\n$$", DD),
    ];
    for (text, now, signs) in cases {
        let wanted = now.replace('x', "x y");
        let tex = wanted.trim_matches(['$', '`']);
        assert_eq!(written_for(text, now, signs, tex, &[]), wanted, "{text:?}");
    }
    // A new formula, where there is none that all else could be compared with.
    assert_eq!(written("from $5 (¦) to 6$", D, "x", &[]), "$x$");
}

#[test]
fn the_whole_document_is_read_only_for_a_block_that_needs_it() {
    let cases = [
        ("b\n\na ¦ b\n\nb", true),
        // No formula can be here, which the whole document would not change.
        ("b\n\na \\¦ b\n\nb", true),
        ("b\n\na `¦` b\n\nb", true),
        ("- b\n\n  \\¦\n\nb", true),
        // No marker makes an item as wide as this one.
        ("  123456789.    b\n\n                ¦\n\nb", false),
    ];
    for (shown, is_enough) in cases {
        let is_read_alone = with_around(shown, "$x$", |around| around.own_lines().is_some());
        assert_eq!(is_read_alone, is_enough, "{shown:?}");
    }
}

#[test]
fn a_long_line_below_is_not_read_whole() {
    let long = "é ".repeat(crate::PIECE_BYTES);
    for below in ["- ", "# ", "> "] {
        let shown = format!("a ¦\n{below}{long}\nb");
        let after = with_around(&shown, "$x$", |around| around.own_lines().map(|own| own.1));
        let length = after.expect("the block is read alone").len();
        assert!(length <= crate::PIECE_BYTES + 1, "{length} below {below:?}");
        assert_eq!(written_for(&shown, "$x$", D, "x\n+ y", &[1]), "$x + y$");
    }
}

#[test]
fn a_long_row_below_makes_a_table_by_all_its_columns() {
    let dashes = "-".repeat(crate::PIECE_BYTES);
    let cases = [
        // Three columns, of which the start of the line has two.
        ("", format!("- |{dashes}|-"), "a|b", "$a|b$"),
        ("", format!("- |{dashes}|-"), "a|b|c", "None"),
        ("> ", format!("> - |{dashes}|-"), "a|b|c", "None"),
        // No row of a table, which the start of the line does not show.
        ("", format!("- |{dashes}a"), "a|b", "$a|b$"),
    ];
    for (prefix, below, tex, wanted) in cases {
        let written = written_for(&format!("{prefix}¦\n{below}\nb"), "$x$", D, tex, &[]);
        assert_eq!(written, wanted, "{tex:?} above {:?}", &below[..5]);
    }
}

#[test]
fn spaces_beside_backticks_stay() {
    let cases = [
        ("¦", "$` x `$", "x y", "$` x y `$"),
        ("¦", "$` \nx `$", "\nx y", "$` \nx y `$"),
        ("> ¦", "$` \n> x `$", "\nx y", "$` \n> x y `$"),
    ];
    for (shown, now, tex, wanted) in cases {
        let choice = with_around(shown, now, |around| {
            let tex = Tex::new(tex, around.at.ending, &around.prefix(), 0);
            choose(around, Signs::Ticks(1), tex, Some(1))
        });
        let Choice::Written(form) = choice else {
            panic!("{choice:?} for {now:?}");
        };
        assert_eq!(form.source, wanted);
    }
}

#[test]
fn a_long_list_of_definitions_does_not_take_the_formula_in() {
    let links = "[l0]: xxxxxxxx\n".repeat(1_500);
    let text = format!("{links}[l0]: x '¦'");
    assert_eq!(written_for(&text, "$f'$", D, "f' + 1", &[]), "$f' + 1$");
    assert_eq!(written_for(&text, "$f'$", D, "f", &[]), "None");
}

#[test]
fn a_formula_makes_no_front_matter() {
    let text = "---\nk: v\n\na\n¦\nb\n";
    assert_eq!(
        written(text, DD, "\nx\n---\u{a0}\n", &[2]),
        "$$\nx ---\u{a0}\n$$"
    );
    let text = "---\n¦ v\n---\n";
    assert_eq!(written(text, D, "x", &[]), "$x$");
    assert_eq!(written(text, D, "x: y", &[]), "None");
}

#[test]
fn a_paragraph_can_get_longer_than_a_piece() {
    let words = "word ".repeat(crate::PIECE_BYTES / 5 - 1);
    for text in [
        format!("{words}¦"),
        format!("¦ {words}\n\nb"),
        format!("> {words}¦ c\n> d\n"),
    ] {
        let tex = "a+".repeat(20);
        let wanted = format!("${tex}$");
        assert_eq!(written(&text, D, &tex, &[]), wanted);
        assert_eq!(
            written(&text, D, &format!("{tex}\n- b"), &[1]),
            format!("${tex} - b$")
        );
    }
}

#[test]
fn a_cell_has_one_line() {
    let cases = [
        ("¦", "x", "$x$"),
        ("¦s", "|x|", "$`|x|`$"),
        ("a¦", "x\ny", "$`x y`$"),
        ("- ¦", "x\n- y", "$x - y$"),
        ("¦", "x % a\ny", "None"),
    ];
    for (shown, tex, wanted) in cases {
        let place = shown.find('¦').expect("the place is marked");
        let cell = CellText::new(
            &shown.replace('¦', ","),
            ByteRange::new(0, shown.len() as u32 - 1),
        );
        let split = Split::alone(cell.piece(), Definitions::default());
        let at = Spot {
            text: &cell.text,
            ending: LineEnding::Lf,
            split: &split,
            piece: 0,
        };
        let around = Around {
            at,
            place: place..place + 1,
        };
        let form = match choose(&around, D, Tex::new(tex, LineEnding::Lf, "", 0), None) {
            Choice::Written(form) => form.source,
            other => format!("{other:?}"),
        };
        assert_eq!(form, wanted, "{tex:?} in {shown:?}");
    }
}
