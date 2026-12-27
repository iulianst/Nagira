use std::collections::HashSet;

use proptest::prelude::*;

use super::{BoxId, BoxName, Place, Tex, TexBox, commands};

/// The formulas that the engine is tested with.
const CORPUS: &str = include_str!("../../../ui/src/math/corpus.txt");

fn corpus() -> impl Iterator<Item = &'static str> {
    CORPUS.lines().filter(|line| !line.starts_with("# "))
}

#[track_caller]
fn read(tex: &str) -> Tex {
    Tex::read(tex).unwrap_or_else(|| panic!("{tex} is not read"))
}

/// The parts of a box with their kinds and bytes, and the boxes of each in brackets.
fn shown(read: &Tex, within: BoxId) -> String {
    let parts = read.boxes()[within.index()].parts.iter().map(|part| {
        let part = &read.parts()[part.index()];
        let boxes = part.boxes.iter().map(|&inner| {
            let TexBox { range, name, .. } = &read.boxes()[inner.index()];
            let parts = shown(read, inner);
            format!(" ({name:?} {}..{}: {parts})", range.start, range.end)
        });
        let range = part.range;
        let boxes: String = boxes.collect();
        format!("{:?} {}..{}{boxes}", part.kind, range.start, range.end)
    });
    parts.collect::<Vec<_>>().join(", ")
}

#[track_caller]
fn check(tex: &str, parts: &str) {
    assert_eq!(shown(&read(tex), BoxId(0)), parts, "{tex}");
}

/// The places in their order, each with the name of its box.
fn places(tex: &str) -> Vec<(u32, BoxName)> {
    let read = read(tex);
    let name = |place: Place| read.boxes()[place.within.index()].name;
    read.places().map(|place| (place.at, name(place))).collect()
}

/// Where the caret can be in the only box of `tex`, or in the one box of its one part.
fn stops(tex: &str) -> Vec<u32> {
    places(tex).into_iter().map(|(at, _)| at).collect()
}

#[track_caller]
fn refused(texts: &[&str]) {
    for tex in texts {
        assert_eq!(Tex::read(tex), None, "{tex}");
    }
}

#[test]
fn parts_and_boxes() {
    check("x^2", "Sign 0..1, Scripts 1..3 (Power 2..3: Sign 2..3)");
    check(
        r"\frac12",
        "Built 0..7 (Numerator 5..6: Sign 5..6) (Denominator 6..7: Sign 6..7)",
    );
    check(
        r"\sqrt[3]{x}",
        "Built 0..11 (RootIndex 6..7: Sign 6..7) (Root 9..10: Sign 9..10)",
    );
    check(
        r"\left(a\middle|b\right)",
        "Built 0..23 (Brackets 6..7: Sign 6..7) (Brackets 15..16: Sign 15..16)",
    );
    check("f'^2", "Sign 0..1, Scripts 1..4 (Power 3..4: Sign 3..4)");
    check("a % c\n b", "Sign 0..1, Space 1..7, Sign 7..8");
    check(
        r"\text{a b}",
        "Built 0..10 (Text 6..9: Sign 6..7, Space 7..8, Sign 8..9)",
    );
    check(
        r"\sum\limits_{i}",
        "Sign 0..11, Scripts 11..15 (Index 13..14: Sign 13..14)",
    );
}

#[test]
fn a_box_without_braces_is_one_sign_or_command() {
    check(
        r"x^\frac{a}{b}",
        "Sign 0..1, Scripts 1..13 (Power 2..13: Built 2..13 \
         (Numerator 8..9: Sign 8..9) (Denominator 11..12: Sign 11..12))",
    );
    check(
        r"\frac\alpha2",
        "Built 0..12 (Numerator 5..11: Sign 5..11) (Denominator 11..12: Sign 11..12)",
    );
    check(r"\sqrt x", "Built 0..7 (Root 6..7: Sign 6..7)");
    check(
        r"\sum_\substack{a\\b}",
        "Sign 0..4, Scripts 4..20 (Index 5..20: Whole 5..20)",
    );
    check(
        "x_1 ^ 2",
        "Sign 0..1, Scripts 1..7 (Index 2..3: Sign 2..3) (Power 6..7: Sign 6..7)",
    );
    // The engine takes only the command itself for the numerator, and no sum for a power.
    refused(&[r"\frac\sqrt23", r"x^\sum", r"x^\left(a\right)", "x^^2"]);
    // It reads these like a power, and of a command that stands for more than one piece it takes only the first.
    check(
        r"\mathop\frac12",
        "Built 0..14 (Group 7..14: Built 7..14 (Numerator 12..13: Sign 12..13) (Denominator 13..14: Sign 13..14))",
    );
    check(r"\hat\iff", "Built 0..8 (Group 4..8: Sign 4..8)");
    refused(&[
        r"\mathop\limsup_x",
        r"\mathrel\iff",
        r"\'\iff",
        r"x^\quad_2",
        r"x^\dots\int",
        r"x^\cdots)",
    ]);
    refused(&[
        "x^",
        r"\frac1",
        r"\sqrt",
        r"\text$x$",
        r"\sqrt\displaystyle",
    ]);
}

#[test]
fn a_blank_before_a_box_without_braces() {
    check(
        r"\text{\c e}",
        "Built 0..11 (Text 6..10: Built 6..10 (Letters 9..10: Sign 9..10))",
    );
    check(
        "\\text{\\'% c\ne}",
        "Built 0..14 (Text 6..13: Built 6..13 (Letters 12..13: Sign 12..13))",
    );
    check("\\sqrt % c\n x", "Built 0..12 (Root 11..12: Sign 11..12)");
    check("\\hat% c\n x", "Built 0..10 (Group 9..10: Sign 9..10)");
    // The engine puts the accent on the blank, and finds no box and no bracket.
    refused(&[
        r"\text{\' e}",
        "\\text{\\c% c\n e}",
        "\\mathop% c\n x",
        "\\big% c\n (",
        "\\left% c\n (x\\right)",
    ]);
}

#[test]
fn a_mark_stands_only_on_a_letter() {
    check("\\alpha\u{301}", "Sign 0..6, Sign 6..8");
    // The engine takes both as one sign, so this is no brace and no power.
    refused(&[
        "{a}\u{301}b}",
        "{a}\u{301}",
        "x^\u{301}",
        "1\u{301}",
        "\u{301}",
    ]);
    // It cannot draw this mark on a letter.
    refused(&["x\u{305}", "\\text{x\u{301}\u{305}}"]);
}

#[test]
fn a_sign_that_the_engine_takes_for_more() {
    check("a≠b", "Sign 0..1, Sign 1..4, Sign 4..5");
    check(r"\hat∑", "Built 0..7 (Group 4..7: Sign 4..7)");
    check(
        r"\text{m²}",
        "Built 0..10 (Text 6..9: Sign 6..7, Sign 7..9)",
    );
    // A power or an index by itself.
    refused(&["x²", "x₁^2", "²", r"\text{$x²$}"]);
    // Commands such as `\neq`, `\sum` and `\mathscr{L}`.
    refused(&["x^≠", r"\sqrt∑", r"\mathop©", r"\text{a≠b}", r"\text{ℒ}"]);
    refused(&["a\u{c}b", "\u{7f}"]);
}

#[test]
fn what_follows_dots_and_a_colon() {
    check(r"\dots+", "Sign 0..5, Sign 5..6");
    check(
        r"\text{\dots, b}",
        "Built 0..15 (Text 6..14: Sign 6..11, Sign 11..12, Space 12..13, Sign 13..14)",
    );
    check(
        r"\colon_2",
        "Sign 0..6, Scripts 6..8 (Index 7..8: Sign 7..8)",
    );
    refused(&[
        r"\text{\dots +}",
        "\\text{\\dots% c\n→}",
        r"\colon\limits x",
        r"\colon \nolimits x",
    ]);
}

#[test]
fn a_mod_has_no_braces_for_the_engine() {
    check(
        r"\mod n^2",
        "Built 0..6 (Group 5..6: Sign 5..6), Scripts 6..8 (Power 7..8: Sign 7..8)",
    );
    check(
        r"\pmod{x^2}^3",
        "Built 0..10 (Group 6..9: Sign 6..7, Scripts 7..9 (Power 8..9: Sign 8..9)), \
         Scripts 10..12 (Power 11..12: Sign 11..12)",
    );
    refused(&[
        r"\mod{x^2}^3",
        r"\mod{x_1} _2",
        r"\mod{\mod{x^2}}^3",
        r"\mod{\quad}\limits x",
        r"\mod{\rm a} c",
        r"\pmod{\rm a} c",
        r"\pod{\color{red}{a}} c",
    ]);
}

#[test]
fn signs_that_a_text_draws_as_one() {
    check(
        r"\text{a---''``-}",
        "Built 0..16 (Text 6..15: Sign 6..7, Sign 7..10, Sign 10..12, Sign 12..14, Sign 14..15)",
    );
    assert_eq!(stops("\\text{-% c\n-}"), [0, 6, 12, 13]);
    // The box is only the first one.
    check(
        r"\text{\textbf--}",
        "Built 0..16 (Text 6..15: Built 6..14 (Text 13..14: Sign 13..14), Sign 14..15)",
    );
    check("--", "Sign 0..1, Sign 1..2");
}

#[test]
fn braces_at_both_ends_of_an_optional_box() {
    check(
        r"\sqrt[{a}]{x}",
        "Built 0..13 (RootIndex 6..9: Built 6..9 (Group 7..8: Sign 7..8)) (Root 11..12: Sign 11..12)",
    );
    for index in ["{a}_b", "a_{b}", r"{a}\}"] {
        read(&format!(r"\sqrt[{index}]{{x}}"));
    }
    // The engine takes the first and the last one off, as if they were a pair.
    refused(&[
        r"\sqrt[{a}_{b}]{x}",
        r"\xrightarrow[{a}\frac{b}{c}]{x}",
        "\\sqrt[% c\n{a}{b}% c\n]{x}",
    ]);
}

#[test]
fn commands_with_their_signs_and_pieces_are_one_part() {
    check(r"\big(x", "Sign 0..5, Sign 5..6");
    check(r"\Big \langle", "Sign 0..12");
    check("e\u{301}x", "Sign 0..3, Sign 3..4");
    check(
        r"\color{red}{x} y",
        "Whole 0..14, Space 14..15, Sign 15..16",
    );
    check(r"\color{red} y", "Whole 0..11, Space 11..12, Sign 12..13");
    check(r"\textcolor{red}{\{x}", "Whole 0..20");
    check("\\ce{A{}% }\n^2+}z", "Whole 0..15, Sign 15..16");
    check(r"\ce{}\pu{/}", "Whole 0..5, Whole 5..11");
    check(r"\kern{1em}~\,", "Space 0..10, Space 10..11, Space 11..13");
    check(
        r"\operatorname*{a}\limits_b",
        "Built 0..24 (Letters 15..16: Sign 15..16), Scripts 24..26 (Index 25..26: Sign 25..26)",
    );
    check(
        r"\genfrac{(}{)}{0pt}{}{a}{b}",
        "Built 0..27 (Numerator 22..23: Sign 22..23) (Denominator 25..26: Sign 25..26)",
    );
    refused(&[
        r"\big",
        r"\bigx",
        r"\kern1em",
        r"\color red",
        r"\ce{a",
        r"\ce{a}}",
        "\\operatorname% c\n *{a}",
    ]);
    check(
        "\\operatorname % c\n*{a}",
        "Built 0..22 (Letters 20..21: Sign 20..21)",
    );
}

#[test]
fn each_cell_of_a_grid_is_a_box() {
    // The blanks before a cell are not in it, and those behind it are.
    check(
        r"\begin{pmatrix} a & \\[2pt]b\end{pmatrix}",
        "Built 0..41 (Cell { row: 0, column: 0 } 16..18: Sign 16..17, Space 17..18) \
         (Cell { row: 0, column: 1 } 20..20: ) (Cell { row: 1, column: 0 } 27..28: Sign 27..28)",
    );
    for name in [
        "matrix",
        "pmatrix",
        "bmatrix",
        "Bmatrix",
        "vmatrix",
        "Vmatrix",
        "smallmatrix",
        "cases",
        "aligned",
    ] {
        let tex = format!(r"\begin{{{name}}}a&b\\c\end{{{name}}}");
        assert_eq!(cells(&tex), [(0, 0), (0, 1), (1, 0)], "{tex}");
    }
    for (rows, count) in [
        ("", 1),
        (r"a\\", 1),
        ("a\\\\ % c\n ", 1),
        (r"a\\\\", 2),
        (r"a\\{}", 2),
        (r"\\&\\[1em]", 3),
        ("a\\\\% c\n[1em]", 1),
        (r"a\\ [b]", 2),
    ] {
        let tex = format!(r"\begin{{matrix}}{rows}\end{{matrix}}");
        assert_eq!(cells(&tex).len(), count, "{tex}");
    }
    assert_eq!(cells(r"\begin{smallmatrix}a\\\end{smallmatrix}").len(), 2);
    let reactions = r"\begin{aligned}\ce{2H2 + SO4^{2-}}&\ce {A^2- ->[x] B v}\end{aligned}";
    assert_eq!(cells(reactions).len(), 2);
    for columns in ["{lcr}", " { l c }", "{c}"] {
        let tex = format!(r"\begin{{array}}{columns}a\end{{array}}");
        assert_eq!(cells(&tex).len(), 1, "{tex}");
    }
    refused(&[
        r"\begin{matrix}a\\[2pt\end{matrix}",
        r"\begin{matrix}a\\[\foo]b\end{matrix}",
        r"\begin{matrix}a\end{matrix}\limits",
    ]);
}

/// The row and the column of each cell in `tex`.
fn cells(tex: &str) -> Vec<(u32, u32)> {
    let read = read(tex);
    let cells = read.boxes().iter().filter_map(|within| match within.name {
        BoxName::Cell { row, column } => Some((row, column)),
        _ => None,
    });
    cells.collect()
}

#[test]
fn other_environments_are_one_piece() {
    for tex in [
        r"\begin{align}a&b\end{align}",
        r"\begin{matrix*}[r]a\end{matrix*}",
        r"\begin{matrix}a\cr b\end{matrix}",
        // The reader cannot know what the engine makes of chemistry, and nothing can be behind the last ones.
        r"\begin{matrix}\ce{A\\B}&c\end{matrix}",
        r"\begin{matrix}\ce{A_{2}\\B}&c\end{matrix}",
        r"\begin{matrix}\ce{A^{2-}&b}\\c\end{matrix}",
        r"\begin{matrix}a&{\ce{A\\B}}\end{matrix}",
        r"\begin{matrix}a\\\ce{}\end{matrix}",
        r"\begin{matrix}a\\\textcolor{red}{\pu{}}\end{matrix}",
        r"\begin{matrix}\ce{A\alpha}&b\end{matrix}",
        r"\begin{aligned}a&=b\notag\\c\end{aligned}",
        r"\begin{aligned}a&=b\nonumber\end{aligned}",
        r"\begin{array}{c|c}a&b\end{array}",
        r"\begin{array}a\end{array}",
        r"\begin{array}{}a\end{array}",
        r"\begin{gather*}a\\[2pt]\end{gather*}",
    ] {
        check(tex, &format!("Whole 0..{}", tex.len()));
    }
    let matrix = r"\begin{dcases} a & \frac{b}{c} \\[2pt] {d} & % \end
        \begin{cases} x \\ y \end{cases} \end{dcases}";
    let tex = format!("a{matrix}^2");
    let read = read(&tex);
    assert_eq!(read.parts().len(), 4);
    assert_eq!(read.boxes().len(), 2);
    assert_eq!(stops(&tex).len(), 6);
    assert_eq!(read.parts()[1].range.len() as usize, matrix.len());
    refused(&[
        r"\begin{matrix}a\end{pmatrix}",
        r"\begin{matrix}a",
        r"\begin{matrix}{a&b}\end{matrix}",
        r"\begin{matrix}\foo\end{matrix}",
        r"\begin{foo}a\end{foo}",
        r"\end{matrix}",
    ]);
}

#[test]
fn a_text_has_its_own_signs() {
    check(
        r"\text{'~\_$x^2$}",
        "Built 0..16 (Text 6..15: Sign 6..7, Space 7..8, Sign 8..10, Built 10..15 \
         (Group 11..14: Sign 11..12, Scripts 12..14 (Power 13..14: Sign 13..14)))",
    );
    check(
        r"\text{\'e\textbf b}",
        r"Built 0..19 (Text 6..18: Built 6..9 (Letters 8..9: Sign 8..9), Built 9..18 (Text 17..18: Sign 17..18))",
    );
    refused(&[
        r"\text{a_b}",
        r"\text{a^b}",
        r"\text{\alpha}",
        r"\text{$x}",
        r"\textasciitilde",
    ]);
}

#[test]
fn what_the_reader_does_not_understand() {
    refused(&[
        r"\def\a{b}",
        r"\newcommand{\a}{b}",
        r"x \tag{1}",
        r"\hline",
        r"\verb|a|",
        r"\text{\verb|}|}",
        r"\phantom{x}",
        r"a \over b",
        r"\htmlStyle{color:red}{x}",
        "a & b",
        r"a \\ b",
        "{a",
        "a}",
        r"\left(a",
        r"\left x\right)",
        r"\middle|",
        "a^2^3",
        "a^2'",
        "f'_1'",
        "a#",
        "$a$",
        r"\foo",
        "\\",
        r"\limits",
        r"\alpha@",
    ]);
}

#[test]
fn at_most_32_boxes_are_in_each_other() {
    let nested = |start: &str, depth: usize, end: &str| {
        [&start.repeat(depth), "x", &end.repeat(depth)].concat()
    };
    for (start, end) in [
        ("{", "}"),
        ("x^{", "}"),
        (r"\sqrt{", "}"),
        (r"\left(", r"\right)"),
        (r"\begin{matrix}", r"\end{matrix}"),
    ] {
        assert!(Tex::read(&nested(start, 32, end)).is_some(), "{start}");
        assert_eq!(Tex::read(&nested(start, 33, end)), None, "{start}");
        assert_eq!(Tex::read(&nested(start, 5_000, end)), None, "{start}");
    }
}

#[test]
fn the_places_of_x_squared() {
    use BoxName::{All, Power};
    let expected = [(0, All), (1, All), (2, Power), (3, Power), (3, All)];
    assert_eq!(places("x^2"), expected);
}

#[test]
fn the_place_is_before_blanks_and_comments() {
    assert_eq!(stops("a  +  b"), [0, 1, 4, 7]);
    assert_eq!(stops(" a % c\n"), [0, 2]);
    assert_eq!(stops(""), [0]);
    assert_eq!(stops(r"a\, b"), [0, 1, 3, 5]);
    assert_eq!(stops("{ }"), [0, 1, 3]);
    // In a text a blank can be seen, but not the one that ends a name.
    assert_eq!(stops(r"\text{a b }"), [0, 6, 7, 8, 9, 10, 11]);
    assert_eq!(stops(r"\text{\ss b}"), [0, 6, 9, 11, 12]);
    assert_eq!(stops("\\text{a% c\nb}"), [0, 6, 7, 12, 13]);
    assert_eq!(stops("\\text{\\ss % c\n b}"), [0, 6, 9, 15, 16, 17]);
    assert_eq!(stops(r"\text{\  b}"), [0, 6, 8, 10, 11]);
    assert_eq!(stops("\\text{\\enspace% c\n b}"), [0, 6, 14, 20, 21]);
    assert_eq!(stops(r"\text{{\ } b}"), [0, 6, 7, 9, 10, 11, 12, 13]);
}

#[test]
fn the_next_box_and_the_one_before() {
    use BoxName::{Denominator, Numerator, Power};
    let read = read(r"\frac{a^2 }{}+b");
    let names = |forward: bool, start: Place| {
        let mut found = Vec::new();
        let mut place = start;
        while let Some(next) = read.next_box(place, forward) {
            found.push((next.at, read.boxes()[next.within.index()].name));
            place = next;
        }
        found
    };
    let start = read.places().next().expect("a place");
    let end = read.places().last().expect("a place");
    assert_eq!(
        names(true, start),
        [(6, Numerator), (8, Power), (12, Denominator)]
    );
    assert_eq!(
        names(false, end),
        [(12, Denominator), (9, Numerator), (9, Power)]
    );
    let elsewhere = Place {
        at: 2,
        within: BoxId(0),
    };
    assert_eq!(read.next(elsewhere), None);
    assert_eq!(read.previous(elsewhere), None);
    assert_eq!(read.next_box(elsewhere, true), None);
}

#[test]
fn forty_nine_formulas_of_the_corpus_are_read() {
    let not_read: Vec<_> = corpus().filter(|tex| Tex::read(tex).is_none()).collect();
    let expected = [
        r"\begin{multline} a + b + c \\ + d \end{multline}",
        r"\mbox{text in mbox}",
        r"x \tag{1}",
        r"\begin{array}{c|c} a & b \\ \hline c & d \end{array}",
        r"\unknowncommand{x}",
        r"\frac{a}{",
        "{}}}}",
    ];
    assert_eq!(not_read, expected);
    assert_eq!(corpus().count() - not_read.len(), 49);
}

#[test]
fn each_command_is_there_once() {
    let mut names = HashSet::new();
    for (name, _) in commands() {
        assert!(name.starts_with('\\'), "{name}");
        assert!(names.insert(name), "{name} is there twice");
    }
    let known: Vec<_> = [r"\frac", r"\sqrt", r"\alpha", r"\textcolor"]
        .into_iter()
        .map(|known| commands().find(|(name, _)| *name == known))
        .collect();
    let expected = [
        Some((r"\frac", 2)),
        Some((r"\sqrt", 1)),
        Some((r"\alpha", 0)),
        Some((r"\textcolor", 2)),
    ];
    assert_eq!(known, expected);
}

/// What is wrong with the ranges: the parts of a box cover all of it one after the other, and the boxes of a part are
/// in it, in their order.
fn problem_of_ranges(tex: &str, read: &Tex) -> Option<String> {
    let mut seen = 0;
    for (index, within) in read.boxes().iter().enumerate() {
        let mut at = within.range.start;
        for &part in &within.parts {
            let part = &read.parts()[part.index()];
            if part.range.start != at || part.range.is_empty() || part.within.index() != index {
                return Some(format!("{part:?} in {within:?}"));
            }
            at = part.range.end;
            if tex.get(part.range.start as usize..at as usize).is_none() {
                return Some(format!("{part:?} cuts a character"));
            }
            let mut inner = part.range.start;
            for each in &part.boxes {
                let range = read.boxes()[each.index()].range;
                if range.start < inner || range.end > at {
                    return Some(format!("{range:?} in {part:?}"));
                }
                inner = range.end;
            }
            seen += 1;
        }
        if at != within.range.end {
            return Some(format!("{within:?} ends at {at}"));
        }
    }
    let all = read.boxes()[0].range;
    (seen != read.parts().len() || (all.start, all.end as usize) != (0, tex.len()))
        .then(|| "a part or a byte is in no box".to_owned())
}

/// What is wrong with the ways through the places.
fn problem_of_places(read: &Tex) -> Option<String> {
    let places: Vec<_> = read.places().collect();
    for (index, &place) in places.iter().enumerate() {
        let before = index.checked_sub(1).map(|before| places[before]);
        if read.next(place) != places.get(index + 1).copied() || read.previous(place) != before {
            return Some(format!("the places beside {place:?}"));
        }
    }
    for (start, forward) in [(places.first(), true), (places.last(), false)] {
        let mut place = *start?;
        let mut met = HashSet::from([place.within]);
        while let Some(next) = read.next_box(place, forward) {
            met.insert(next.within);
            place = next;
        }
        if met.len() != read.boxes().len() {
            return Some(format!("only {met:?}, forward: {forward}"));
        }
    }
    None
}

/// Texts of pieces that make most kinds of parts, right and wrong.
fn pieces() -> impl Strategy<Value = String> {
    let pieces = prop::sample::select(vec![
        "x",
        "2",
        "+",
        " ",
        "\n",
        "% c\n",
        "%",
        "{",
        "}",
        "{}",
        "^",
        "_",
        "'",
        "^2",
        "_{i}",
        "[",
        "]",
        "(",
        "~",
        "$",
        "&",
        "\\",
        r"\\",
        r"\ ",
        r"\,",
        r"\alpha",
        r"\sum",
        r"\limits",
        r"\frac",
        r"\frac{a}{b}",
        r"\sqrt",
        r"\sqrt[3]",
        r"\text",
        r"\text{a ",
        r"\'",
        r"\left(",
        r"\middle|",
        r"\right)",
        r"\right.",
        r"\big(",
        r"\displaystyle",
        r"\color{red}",
        r"\ce{",
        r"\begin{matrix}",
        r"\end{matrix}",
        r"\operatorname*",
        r"\overset",
        r"\kern{1em}",
        "é",
        "e\u{301}",
        "日",
        "²",
        "∑",
    ]);
    prop::collection::vec(pieces, 0..24).prop_map(|pieces| pieces.concat())
}

#[test]
fn every_byte_belongs_to_a_part() {
    for tex in corpus() {
        if let Some(read) = Tex::read(tex) {
            assert_eq!(problem_of_ranges(tex, &read), None, "{tex}");
        }
    }
}

#[test]
fn each_place_is_reached() {
    for tex in corpus() {
        if let Some(read) = Tex::read(tex) {
            assert_eq!(problem_of_places(&read), None, "{tex}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8_000))]

    #[test]
    fn random_pieces_are_read_whole_or_not_at_all(tex in pieces()) {
        if let Some(read) = Tex::read(&tex) {
            prop_assert_eq!(problem_of_ranges(&tex, &read), None);
            prop_assert_eq!(problem_of_places(&read), None);
        }
    }

    #[test]
    fn random_texts_do_not_panic(tex in r"[\\{}\[\]^_'$%&~ \na-c\PC]{0,40}") {
        if let Some(read) = Tex::read(&tex) {
            prop_assert_eq!(problem_of_ranges(&tex, &read), None);
            prop_assert_eq!(problem_of_places(&read), None);
        }
    }
}
