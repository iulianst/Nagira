use std::borrow::Cow;
use std::time::{Duration, Instant};

use proptest::prelude::*;

use crate::web::tests::without_addresses;
use crate::{Block, Inline, flatten_text, parse, parse_for_reading};

mod alone;

/// The inlines of every paragraph, heading and cell.
pub(crate) fn leaves<'b, 'a>(blocks: &'b [Block<'a>]) -> Vec<&'b [Inline<'a>]> {
    let of_one = |block: &'b Block<'a>| match block {
        Block::Heading { inlines, .. } | Block::Paragraph { inlines, .. } => vec![&inlines[..]],
        Block::Quote { blocks, .. } => leaves(blocks),
        Block::List { items, .. } => items.iter().flat_map(|item| leaves(&item.blocks)).collect(),
        Block::Table { head, rows, .. } => {
            let cells = head.iter().chain(rows.iter().flatten());
            cells.map(Vec::as_slice).collect()
        }
        Block::CodeBlock { .. } | Block::ThematicBreak { .. } => Vec::new(),
    };
    blocks.iter().flat_map(of_one).collect()
}

/// The TeX, the source and `is_display` of each formula in `inlines`.
fn formulas_in(inlines: &[Inline<'_>]) -> Vec<(String, String, bool)> {
    let of_one = |inline: &Inline<'_>| match inline {
        Inline::Math {
            tex,
            source,
            is_display,
        } => vec![(tex.clone(), source.clone(), *is_display)],
        Inline::Emphasis { inlines }
        | Inline::Strong { inlines }
        | Inline::Strikethrough { inlines }
        | Inline::Link { inlines, .. } => formulas_in(inlines),
        Inline::Text(_) | Inline::Html(_) | Inline::Code(_) | Inline::Image { .. } => Vec::new(),
    };
    inlines.iter().flat_map(of_one).collect()
}

/// The TeX of each formula, and whether it is one with `$$`.
fn f(text: &str) -> Vec<(String, bool)> {
    let blocks = parse_for_reading(text);
    let all = leaves(&blocks).into_iter().flat_map(formulas_in);
    all.map(|(tex, _, is_display)| (tex, is_display)).collect()
}

#[track_caller]
fn check(text: &str, inline: &[&str]) {
    let expected: Vec<_> = inline.iter().map(|&tex| (tex.to_owned(), false)).collect();
    assert_eq!(f(text), expected, "{text:?}");
}

#[track_caller]
fn check_display(text: &str, tex: &str) {
    assert_eq!(f(text), [(tex.to_owned(), true)], "{text:?}");
}

/// The inlines of the only leaf of `text`.
#[track_caller]
fn only(text: &str) -> Vec<Inline<'_>> {
    let blocks = parse_for_reading(text);
    let all = leaves(&blocks);
    assert_eq!(all.len(), 1, "{text:?}: {blocks:?}");
    all[0].to_vec()
}

/// The address and the flat text of each link and image of the only leaf of `text`.
#[track_caller]
fn links(text: &str) -> Vec<(String, String)> {
    let of_one = |inline: &Inline<'_>| match inline {
        Inline::Link { dest, inlines } => {
            Some((dest.to_string(), flatten_text(inlines).into_owned()))
        }
        Inline::Image { dest, alt } => Some((dest.to_string(), alt.to_string())),
        _ => None,
    };
    only(text).iter().filter_map(of_one).collect()
}

#[track_caller]
fn check_link(text: &str, dest: &str, label: &str) {
    assert_eq!(
        links(text),
        [(dest.to_owned(), label.to_owned())],
        "{text:?}"
    );
}

#[test]
fn amounts_and_names_are_no_formulas() {
    for text in [
        "costs $5 and $10",
        "$5-$10",
        "US$5/CA$6",
        "5$, 10$ or 20$",
        "**$5** or **$10**",
        "$HOME/$USER",
        "PATH=$PATH:$HOME",
        "$n$th",
        "a$x$",
        "[$HOME](/a) and [$USER](/b)",
        "(5 $) ou (6 $)",
        "(5\u{a0}$) ou (6\u{a0}$)",
        "$x$$y$",
        "$ x $",
        "$ x$",
        "$x $",
        "$x\\$",
        "$",
        "$$",
        "$$ $$",
        "$$$x$$$",
        "$$$x$$",
        "$$x$$$",
        "$x [y$](/a)",
        "$$x [y$$](/a)",
        "<https://a.b/$x$>",
        "<$x$@a.b>",
    ] {
        check(text, &[]);
    }
}

#[test]
fn formulas_within_text() {
    for (text, tex) in [
        ("设$x$为", "x"),
        ("($x$)", "x"),
        ("$x$-axis", "x"),
        ("the $5 $x$", "x"),
        ("$n^{th}$", "n^{th}"),
        ("$f[x](y)$", "f[x](y)"),
        ("$5 or 10$", "5 or 10"),
        ("$5 or US$ 6", "5 or US"),
        ("\\$5 and $x$", "x"),
        ("\\$$x$", "x"),
        ("\\\\$x$", "x"),
        ("$\\$5$", "\\$5"),
        ("`$a` and $b$", "b"),
        ("# $x$", "x"),
    ] {
        check(text, &[tex]);
    }
    check("$a_b$ and $c_d$", &["a_b", "c_d"]);
    check_display("a $$x$$ b", "x");
    check_display("$$\\text{if $x$}$$", "\\text{if $x$}");
    check_display("$$a `b` c$$", "a `b` c");
}

#[test]
fn formulas_in_inline_code() {
    for text in [
        "costs $`5` or $`6`",
        "use `$`x`$`",
        "\\$`x`$",
        "$5 for `x`$",
        "$a `x` b$",
    ] {
        check(text, &[]);
    }
    for (text, tex) in [
        ("$`a_1`$", "a_1"),
        ("x$`a`$y", "a"),
        ("$``a`b``$", "a`b"),
        ("$` $5 `$", "$5"),
        ("$`a`$`b`$", "a"),
        ("$$`x`$ y$", "x"),
        ("$`x`$y z$", "x"),
        ("$a $`x`$ b$", "x"),
        ("$$a $`x`$ b$$", "x"),
    ] {
        check(text, &[tex]);
    }
    // The signs in the middle are one run.
    check("$`a`$$`b`$", &["a", "b"]);
    let text = "$`a % note\nb`$";
    check(text, &["a % note\nb"]);
    assert_eq!(formulas_in(&only(text))[0].1, text);
}

#[test]
fn inline_code_of_only_spaces_is_no_formula() {
    for text in ["$` `$", "$`  `$", "a $`   `$ b", "$`` ``$", "$$` `$$"] {
        check(text, &[]);
    }
    check_display("$$` `$$x$$", "x");
    check_display("$$a` `$$", "a` `");
    check("$` `$ and $`x`$", &["x"]);
}

#[test]
fn a_formula_shows_no_null_character() {
    check("$`a\0b`$", &["a\u{fffd}b"]);
    check("$a\0b$ \0 $x$", &["a\u{fffd}b", "x"]);
}

#[test]
fn amounts_stay_bold() {
    let text = "**$5** or **$10** for $x$";
    check(text, &["x"]);
    let inlines = only(text);
    for (index, amount) in [(0, "$5"), (2, "$10")] {
        let inside = vec![Inline::Text(amount.into())];
        assert_eq!(inlines[index], Inline::Strong { inlines: inside });
    }
}

#[test]
fn a_formula_has_no_quote_marks() {
    for line_break in ["\n", "\r\n", "\r"] {
        let text = "> $$\n> a\n> \\{b\n> $$".replace('\n', line_break);
        check_display(&text, "\na\n\\{b\n");
    }
    check("> $`a\n> b`$", &["a\nb"]);
    check("> >\t$`a\n>\t> b`$", &["a\nb"]);
    // This far in it is no quote mark.
    check("> > $`a\n>      > b`$", &["a\n> b"]);
    check("> a $x\n>$ b", &[]);
    check("> $$\n> $$", &[]);
    assert_eq!(flatten_text(&only("10. > $x$ a\n    > b")), "$x$ a b");
}

#[test]
fn a_quote_in_a_list_keeps_no_marks() {
    // Each second line is behind the indents of the items around the quote.
    for (first, second) in [
        ("10. > ", "    > "),
        ("- - > ", "    > "),
        ("- > ", "     > "),
        ("   - > ", "        > "),
        ("-\t> ", "\t> "),
        ("> 10. > ", ">     > "),
        ("- > - > ", "  >   > "),
        ("- a\n\n  10) > ", "      > "),
        ("-\n  > ", "  > "),
    ] {
        let of = |inside: &str| first.to_owned() + &inside.replace('\n', &format!("\n{second}"));
        let last = |text: &str| {
            flatten_text(leaves(&parse_for_reading(text)).last().unwrap()).into_owned()
        };
        check(&of("$`a\nb`$"), &["a\nb"]);
        assert_eq!(last(&of("`a\nb` $x$")), "a b $x$", "{first:?}");
        assert_eq!(last(&of("<a\nb> $x$")), "<a\nb> $x$", "{first:?}");
        assert_eq!(last(&of("[a\n](b) $x$")), "a  $x$", "{first:?}");
    }
    // This far in it is no quote mark.
    check("- > $`a\n      > b`$", &["a\n> b"]);
}

#[test]
fn a_block_ends_a_formula() {
    check("$$\na\n+ b\n$$", &[]);
    check("$$\na\n\nb\n$$", &[]);
}

#[test]
fn a_line_that_starts_within_code_or_html_or_a_link_stays() {
    let inlines = only("> `a\n> b` $x$");
    assert_eq!(inlines[0], Inline::Code("a b".into()));
    let inlines = only("> a <b\n> c> $x$");
    assert_eq!(inlines[1], Inline::Html("<b\nc>".into()));
    check_link("> [a](b\n> 'c') $x$", "b", "a");
    check_link("> [a\n> ](b) c $x$", "b", "a ");
    check_link("> [a][q\n> r] $x$\n\n[q r]: /u", "/u", "a");
}

#[test]
fn formulas_in_cells() {
    let table = "|$x$|$\\|y\\|$|\n|-|-|";
    check(table, &["x", "|y|"]);
    let blocks = parse_for_reading(table);
    assert!(matches!(&blocks[0], Block::Table { head, .. } if head.len() == 2));
    let paragraph = "$a|b$ | c\n|-|-|";
    check(paragraph, &["a|b"]);
    only(paragraph);
    // Outside a table, `\|` is another sign.
    check("$\\|x\\|$", &["\\|x\\|"]);
}

#[test]
fn a_formula_does_not_start_a_code_block() {
    let text = "```$x`$\nafter";
    assert_eq!(f(text).len(), 1);
    assert!(flatten_text(&only(text)).ends_with(" after"));
}

#[test]
fn links_keep_their_addresses() {
    let inlines = only("[$x$](y)");
    assert!(matches!(&inlines[0], Inline::Link { inlines, .. } if formulas_in(inlines).len() == 1));
    check_link("[$x$](y)", "y", "$x$");
    let text = "[$x$] and [1]\n\n[$x$]: /u";
    check_link(text, "/u", "$x$");
    assert_eq!(flatten_text(&only(text)), "$x$ and [1]");

    let with_definitions = |link: &str| format!("{link}\n\n[$x$ b]: /u1\n[$x$]: /u2\n[q]: /u3");
    check_link(&with_definitions("[a][$x$ b] $z$"), "/u1", "a");
    check_link(&with_definitions("[$x$][]"), "/u2", "$x$");
    check_link(&with_definitions("![a $x$][q]"), "/u3", "a $x$");
    // The first link is in the formula, so it is none.
    check_link(&with_definitions("$a[q]$ [$x$]"), "/u2", "$x$");

    let expected = ["https://a.b/$x", "https://c.d/$y"].map(|url| (url.to_owned(), url.to_owned()));
    assert_eq!(links("<https://a.b/$x> and <https://c.d/$y>"), expected);
}

#[test]
fn a_text_whose_formulas_do_not_all_come_back_shows_its_source() {
    // With `$]$` as a formula it is a link, which has the other one in its title.
    let text = "[$]$ ](/a '$b$')";
    check(text, &[]);
    assert_eq!(flatten_text(&only(text)), text);
}

/// Without the `[` of the formula, the brackets of the copy go together in another way.
#[test]
fn no_name_of_a_link_is_shown() {
    for source in [
        "[$[$]][r]\n\n[r]: /u",
        "![$[$]][r]\n\n[r]: /u",
        "[q $[$]][r]\n\n[r]: /u",
        "[$$[$$]][r]\n\n[r]: /u",
    ] {
        let read = format!("{:?}", parse_for_reading(source));
        assert!(!read.contains("\\u{1}"), "{source:?}: {read}");
        assert!(read.contains("/u"), "{source:?}: {read}");
    }
}

/// A copy of a long address for each link to it would take the square of the memory.
#[test]
fn links_borrow_their_address() {
    let inlines = only("[$x$][r]\n\n[r]: /long");
    let is_borrowed = |dest: &Cow<'_, str>| matches!(dest, Cow::Borrowed("/long"));
    assert!(matches!(&inlines[0], Inline::Link { dest, .. } if is_borrowed(dest)));
}

#[test]
fn escapes_tasks_and_entities_stay() {
    let inlines = only("\\*a* $x$");
    assert_eq!(flatten_text(&inlines), "*a* $x$");
    assert!(
        !inlines
            .iter()
            .any(|one| matches!(one, Inline::Emphasis { .. }))
    );
    assert_eq!(flatten_text(&only("&ngE; $x$")), "\u{2267}\u{338} $x$");

    let blocks = parse_for_reading("- [ ] $x$");
    let Block::List { items, .. } = &blocks[0] else {
        panic!("a list: {blocks:?}");
    };
    let task = items[0].task.expect("a task");
    assert_eq!((task.range.start, task.range.end), (2, 5));
    check("- [ ] $x$", &["x"]);
}

#[test]
fn front_matter_stays_code() {
    let text = "---\na: $x$\n---\n\n$y$";
    let blocks = parse_for_reading(text);
    assert!(matches!(&blocks[0], Block::CodeBlock { text, .. } if text == "a: $x$\n"));
    check(text, &["y"]);
}

#[test]
fn a_text_with_the_mark_shows_its_source() {
    let text = "a\u{1} $x$";
    check(text, &[]);
    assert_eq!(flatten_text(&only(text)), text);
}

#[test]
fn the_other_modes_see_no_formulas() {
    let blocks = parse("$x$ and $$y$$");
    assert_eq!(leaves(&blocks), [[Inline::Text("$x$ and $$y$$".into())]]);
}

/// The shortest of three times that `count` of `piece`, between `start` and `tail`, take.
pub(crate) fn time(start: &str, piece: &str, count: usize, tail: &str) -> Duration {
    let text = start.to_owned() + &piece.repeat(count) + tail;
    let once = || {
        let start = Instant::now();
        std::hint::black_box(parse_for_reading(&text));
        start.elapsed()
    };
    once().min(once()).min(once())
}

#[test]
fn the_time_grows_with_the_length_and_not_its_square() {
    for (piece, tail) in [
        ("$$ ", ""),
        ("$`x`$ ", ""),
        ("$x `c` ", ""),
        ("$x$\n", ""),
        ("[$x$][r] ", "\n\n[r]: /u"),
    ] {
        let (few, many) = (
            time("", piece, 10_000, tail),
            time("", piece, 100_000, tail),
        );
        assert!(many < few * 30, "{piece:?}: {few:?}, {many:?}");
    }
}

/// What random documents are made of.
const FORMULAS: [&str; 7] = ["$x$", "$y+1$", "$`a`$", "$$z$$", "$a\nb$", "$", "x"];
pub(crate) const SIGNS: [&str; 32] = [
    " ", "\n", "\r\n", "\r", "*", "**", "_", "~~", "`", "\\", "[", "](/a)", "]", "][]", "[r]",
    "[1]", "![", "|", "\\|", "> ", ">", "- ", "1. ", "- [ ] ", "# ", "<b>", "<b\nc>", "&amp;",
    "  \n", "\t", "    ", "é",
];
const LINES: [&str; 8] = [
    "\n\n[r]: /r\n",
    "\n\n[1]: /1\n",
    "\n\n[q $x$]: /q\n",
    "[q $x$]",
    "\n|-|-|\n",
    "\n===\n",
    // The space ends the plain address that is left when a `\` is before the `<`.
    "<http://a.b/$> ",
    "<!-- $ -->",
];

/// The kinds, ranges and tasks of the blocks.
pub(crate) fn shape(blocks: &[Block<'_>]) -> Vec<String> {
    let of_one = |block: &Block<'_>| match block {
        Block::Heading { level, range, .. } => vec![format!("heading {level} {range:?}")],
        Block::Paragraph { range, .. } => vec![format!("paragraph {range:?}")],
        Block::CodeBlock { .. } | Block::ThematicBreak { .. } => vec![format!("{block:?}")],
        Block::Quote { range, blocks } => {
            vec![format!("quote {range:?} {:?}", shape(blocks))]
        }
        Block::List {
            ordered,
            range,
            items,
        } => {
            let item = |item: &crate::ListItem<'_>| {
                format!("{:?} {:?} {:?}", item.range, item.task, shape(&item.blocks))
            };
            let items: Vec<String> = items.iter().map(item).collect();
            vec![format!("list {ordered:?} {range:?} {items:?}")]
        }
        Block::Table {
            range,
            alignments,
            head,
            rows,
        } => {
            let cells: Vec<usize> = rows.iter().map(Vec::len).collect();
            vec![format!(
                "table {range:?} {alignments:?} {} {cells:?}",
                head.len()
            )]
        }
    };
    blocks.iter().flat_map(of_one).collect()
}

/// The flat text, with each run of spaces and breaks as one space.
fn spaced(inlines: &[Inline<'_>]) -> String {
    let text = flatten_text(inlines);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `source` has no sign of Markdown, so that it was the same text without its formula.
fn is_plain(source: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || " \n$+é".contains(c);
    source.chars().all(is_plain)
}

/// The alt texts in `inlines` that can have a formula.
fn alts_with_signs(inlines: &[Inline<'_>]) -> Vec<String> {
    let of_one = |inline: &Inline<'_>| match inline {
        Inline::Image { alt, .. } if alt.contains('$') => vec![alt.to_string()],
        Inline::Emphasis { inlines }
        | Inline::Strong { inlines }
        | Inline::Strikethrough { inlines }
        | Inline::Link { inlines, .. } => alts_with_signs(inlines),
        _ => Vec::new(),
    };
    inlines.iter().flat_map(of_one).collect()
}

fn document() -> impl Strategy<Value = String> {
    let pieces = [&FORMULAS[..], &SIGNS[..], &LINES[..]].concat();
    prop::collection::vec(prop::sample::select(pieces), 0..=14).prop_map(|all| all.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn all_but_the_formulas_is_as_without_them(text in document()) {
        let (plain, math) = (parse(&text), parse_for_reading(&text));
        prop_assert_eq!(shape(&plain), shape(&math));
        for (before, after) in leaves(&plain).into_iter().zip(leaves(&math)) {
            let (before, after) = (&without_addresses(before)[..], &without_addresses(after)[..]);
            let formulas = formulas_in(after);
            let alts = alts_with_signs(after);
            if formulas.is_empty() && alts.is_empty() {
                prop_assert_eq!(before, after);
            } else if formulas.iter().map(|(_, source, _)| source).chain(&alts).all(|one| is_plain(one)) {
                prop_assert_eq!(spaced(before), spaced(after));
            }
        }
    }
}
