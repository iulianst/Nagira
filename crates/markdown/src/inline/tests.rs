use super::*;
use crate::split;

/// The inline constructs of the first piece of `text`, each with its source.
fn found(text: &str) -> Vec<(&str, InlineKind)> {
    let split = split(text);
    inlines(text, &split.pieces[0], &split.definitions)
        .into_iter()
        .map(|inline| (slice(text, inline.range), inline.kind))
        .collect()
}

fn slice(text: &str, range: ByteRange) -> &str {
    &text[range.start as usize..range.end as usize]
}

/// The source of the constructs that are not text.
fn constructs(text: &str) -> Vec<&str> {
    let mut found = found(text);
    found.retain(|(_, kind)| *kind != InlineKind::Text);
    found.into_iter().map(|(source, _)| source).collect()
}

/// The content of the inline code that is all of `text`.
fn code(text: &str) -> &str {
    match &found(text)[0].1 {
        InlineKind::Code { content } => slice(text, *content),
        other => panic!("expected code, got {other:?}"),
    }
}

#[test]
fn constructs_have_their_whole_range() {
    assert_eq!(
        constructs("a **b *c* d** ~~e~~ [f](g \"h\")\n"),
        ["**b *c* d**", "*c*", "~~e~~", "[f](g \"h\")"]
    );
}

#[test]
fn a_link_and_an_image_carry_what_they_show() {
    let link = InlineKind::Link { dest: "b".into() };
    assert_eq!(found("[a](b)")[0], ("[a](b)", link));
    let image = InlineKind::Image {
        alt: "a b c".into(),
    };
    assert_eq!(
        found("![a *b*\n![c](d)](e)"),
        [("![a *b*\n![c](d)](e)", image)]
    );
}

#[test]
fn code_content_leaves_out_the_ticks_and_one_space() {
    assert_eq!(code("`` a`b ``"), "a`b");
    assert_eq!(code("`  `"), "  ");
    assert_eq!(code("`  a `"), " a");
    assert_eq!(code("`\na\n`"), "a");
}

#[test]
fn escapes_and_entities_are_characters() {
    assert_eq!(
        found("a\\*b&amp;"),
        [
            ("a", InlineKind::Text),
            ("\\*", InlineKind::Character("*".into())),
            ("b", InlineKind::Text),
            ("&amp;", InlineKind::Character("&".into())),
        ]
    );
    // An escaped backslash does not escape what is after it.
    assert_eq!(constructs("\\\\*a*"), ["\\\\", "*a*"]);
}

#[test]
fn reference_links_need_the_definitions() {
    let text = "[a]\n\n[a]: x\n";
    let split = split(text);
    let kinds = |definitions| {
        inlines(text, &split.pieces[0], definitions)
            .into_iter()
            .map(|inline| inline.kind)
            .collect::<Vec<_>>()
    };
    let link = InlineKind::Link { dest: "x".into() };
    assert_eq!(kinds(&split.definitions)[0], link);
    assert!(
        kinds(&Definitions::default())
            .iter()
            .all(|kind| *kind == InlineKind::Text)
    );
}

#[test]
fn markers_on_the_next_line_belong_to_the_break() {
    for (text, marker) in [
        ("> a\n> b", "> "),
        ("- a\n  b", "  "),
        ("> - a\n>   b", ">   "),
        ("123. > a\n     > b", "     > "),
        ("   - > a\n      > b", "      > "),
        ("> a\nb", ""),
    ] {
        for ending in ["\n", "\r\n", "\r"] {
            let text = text.replace('\n', ending);
            let expected = format!("{ending}{marker}");
            assert_eq!(
                found(&text),
                [
                    ("a", InlineKind::Text),
                    (expected.as_str(), InlineKind::SoftBreak),
                    ("b", InlineKind::Text),
                ],
                "{text:?}"
            );
        }
    }
}

#[test]
fn a_hard_break_has_the_spaces_or_the_backslash() {
    for (text, expected) in [
        ("a  \n b", "  \n "),
        ("a    \n b", "  \n "),
        ("> a\\\r\n> b", "\\\r\n> "),
    ] {
        assert_eq!(found(text)[1], (expected, InlineKind::HardBreak));
    }
}

#[test]
fn code_and_html_over_two_lines_have_a_break_inside() {
    assert_eq!(found("> `a\n> b`")[1], ("\n> ", InlineKind::SoftBreak));
    assert_eq!(found("- `a\r\n  b`")[1], ("\r\n  ", InlineKind::SoftBreak));
    assert_eq!(
        found("> <b\n> c>"),
        [
            ("<b\n> c>", InlineKind::Html),
            ("\n> ", InlineKind::HardBreak)
        ]
    );
    // The parser drops a break at the edge of code.
    assert_eq!(found("`\na\n`").len(), 1);
}

#[test]
fn a_lazy_line_is_part_of_the_paragraph() {
    assert_eq!(found("> a\n===")[2], ("===", InlineKind::Text));
}

/// Checks the kinds and ranges of the first piece of `text`, read with its formulas.
#[track_caller]
fn check_math(text: &str, expected: &[(Range<usize>, InlineKind)]) {
    let split = split(text);
    let found: Vec<(Range<usize>, InlineKind)> =
        inlines(text, &split.pieces[0], &split.definitions)
            .into_iter()
            .map(|inline| {
                let range = inline.range.start as usize..inline.range.end as usize;
                (range, inline.kind)
            })
            .collect();
    assert_eq!(found, expected, "{text:?}");
}

fn math(tex: &str, signs: Signs) -> InlineKind {
    let tex = tex.to_owned();
    InlineKind::Math { tex, signs }
}

#[test]
fn a_formula_has_its_place() {
    let x = || math("x", Signs::Dollar);
    check_math(
        "a $x$ b",
        &[
            (0..2, InlineKind::Text),
            (2..5, x()),
            (5..7, InlineKind::Text),
        ],
    );
    check_math("**$x$**", &[(0..7, InlineKind::Strong), (2..5, x())]);
    let link = InlineKind::Link { dest: "u".into() };
    check_math("[$x$](u)", &[(0..8, link), (1..4, x())]);
    check_math("$a_1 b_1$", &[(0..9, math("a_1 b_1", Signs::Dollar))]);
    check_math("$a\\$b$", &[(0..6, math("a\\$b", Signs::Dollar))]);
    check_math(
        "$`x`$s",
        &[(0..5, math("x", Signs::Ticks(1))), (5..6, InlineKind::Text)],
    );
    check_math("> $$\n> x\n> $$", &[(2..13, math("\nx\n", Signs::Dollars))]);
    for text in ["$5-$10", "$x$s", "$ x$", "\\$x$"] {
        let split = split(text);
        let found = inlines(text, &split.pieces[0], &split.definitions);
        let is_math = |inline: &InlineRange| matches!(inline.kind, InlineKind::Math { .. });
        assert!(!found.iter().any(is_math), "{text:?}: {found:?}");
    }
}

/// The names in the copy that is read are longer or shorter than what they stand for.
#[test]
fn what_is_beside_a_formula_has_its_place() {
    let x = || math("x", Signs::Dollar);
    let link = || InlineKind::Link { dest: "/u".into() };
    check_math(
        "> *a $x$\r\n> b* \\*&amp;",
        &[
            (2..14, InlineKind::Emphasis),
            (3..5, InlineKind::Text),
            (5..8, x()),
            (8..12, InlineKind::SoftBreak),
            (12..13, InlineKind::Text),
            (14..15, InlineKind::Text),
            (15..17, InlineKind::Character("*".into())),
            (17..22, InlineKind::Character("&".into())),
        ],
    );
    check_math(
        "[$x$][r] [r][] [r] b\n\n[r]: /u",
        &[
            (0..8, link()),
            (1..4, x()),
            (8..9, InlineKind::Text),
            (9..14, link()),
            (10..11, InlineKind::Text),
            (14..15, InlineKind::Text),
            (15..18, link()),
            (16..17, InlineKind::Text),
            (18..20, InlineKind::Text),
        ],
    );
    check_math(
        "$``x``$ ` a ` \\\\$x$",
        &[
            (0..7, math("x", Signs::Ticks(2))),
            (7..8, InlineKind::Text),
            (
                8..13,
                InlineKind::Code {
                    content: ByteRange::new(10, 11),
                },
            ),
            (13..14, InlineKind::Text),
            (14..16, InlineKind::Character("\\".into())),
            (16..19, x()),
        ],
    );
}

#[test]
fn the_text_of_an_image_has_the_source_of_its_formulas() {
    let image = InlineKind::Image {
        alt: "a $x +y$".into(),
    };
    check_math("![a $x\n+y$](u)", &[(0..14, image)]);
}
