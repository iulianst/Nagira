pub(super) mod build;
mod grid;
pub(super) mod scripts;

use std::thread;

use proptest::prelude::*;
use ratex_parser::parse;
use rune::Color;

use super::weight::{Count, MAX_PIECES, MAX_STRETCHED, count_and_adapt};
use super::{Bitmap, Look, draw};

const INK: [u8; 3] = [187, 190, 191];

pub(super) fn drawn_in(tex: &str, is_display: bool) -> Result<Bitmap, String> {
    let [red, green, blue] = INK;
    draw(
        tex,
        is_display,
        Look::new(30.0, Color::srgb_u8(red, green, blue)),
    )
}

/// `tex` in display style, which has to be drawn.
pub(super) fn drawn(tex: &str) -> Bitmap {
    drawn_in(tex, true).unwrap_or_else(|why| panic!("{tex}: {why}"))
}

/// Why `tex` is not drawn in display style.
pub(super) fn refused(tex: &str) -> String {
    match drawn_in(tex, true) {
        Ok(_) => panic!("{tex} is drawn"),
        Err(why) => why,
    }
}

fn counted(tex: &str) -> Count {
    count_and_adapt(&mut parse(tex).unwrap_or_else(|why| panic!("{tex}: {why}")))
}

fn matrix(rows: usize, columns: usize, cell: &str) -> String {
    let row = vec![cell; columns].join("&");
    let rows = vec![row; rows].join(r"\\");
    format!(r"\begin{{matrix}}{rows}\end{{matrix}}")
}

/// Runs `test` with the stack that the formulas are drawn with.
fn with_large_stack(test: impl FnOnce() + Send + 'static) {
    let thread = thread::Builder::new().stack_size(8 * 1024 * 1024);
    let thread = thread.spawn(test).expect("a thread can be started");
    assert!(thread.join().is_ok(), "the test on the thread failed");
}

#[test]
fn the_corpus_is_drawn_but_for_three_formulas() {
    let wrong = [r"\unknowncommand{x}", r"\frac{a}{", "{}}}}"];
    let formulas = include_str!("../corpus.txt")
        .lines()
        .filter(|line| !line.starts_with("# "));
    let mut count = 0;
    for tex in formulas {
        count += 1;
        let is_chemistry = tex.starts_with(r"\ce") || tex.starts_with(r"\pu");
        if is_chemistry && !cfg!(feature = "mhchem") {
            continue;
        }
        for is_display in [true, false] {
            let is_wrong = wrong.contains(&tex) || (!is_display && tex == r"x \tag{1}");
            let result = drawn_in(tex, is_display);
            assert_eq!(result.is_err(), is_wrong, "{tex}: {:?}", result.err());
        }
    }
    assert_eq!(count, 56);
}

#[test]
fn a_letter_has_its_size_and_the_color_of_the_ink() {
    let x = drawn("x");
    let size = x.size;
    assert!((size.width - 0.572).abs() < 0.001, "{size:?}");
    assert!((size.ascent - 0.431).abs() < 0.001, "{size:?}");
    assert!(size.descent.abs() < 0.001, "{size:?}");
    assert_eq!((x.width, x.height), (24, 20));

    let (pixels, _) = x.rgba.as_chunks::<4>();
    let inked: Vec<_> = pixels.iter().filter(|pixel| pixel[3] > 0).collect();
    assert!(inked.iter().any(|pixel| pixel[3] > 200));
    for pixel in inked {
        // Rune draws with the color multiplied by the alpha, so little is left of the color where that is low.
        let near = (128 / pixel[3] + 1).max(2);
        let is_ink = pixel.iter().zip(INK).all(|(a, b)| a.abs_diff(b) <= near);
        assert!(is_ink, "{pixel:?}");
    }
}

#[test]
fn a_color_stays_but_for_black() {
    assert_eq!(drawn(r"\color{black}x").rgba, drawn("x").rgba);
    let red = drawn(r"\color{red}x").rgba;
    let (pixels, _) = red.as_chunks::<4>();
    assert!(pixels.iter().any(|pixel| pixel[3] > 200));
    let is_red = |pixel: &[u8; 4]| pixel[0] > 250 && pixel[1] < 5 && pixel[2] < 5;
    assert!(pixels.iter().all(|pixel| pixel[3] < 50 || is_red(pixel)));

    // Black that can be seen through is the ink too, and can still be seen through.
    let faint = drawn(r"\color{#00000080}x").rgba;
    let (pixels, _) = faint.as_chunks::<4>();
    assert!(pixels.iter().all(|pixel| pixel[3] < 140));
    assert!(pixels.iter().any(|pixel| pixel[0] > 150));
}

#[test]
fn black_stays_behind_letters_but_not_in_lines() {
    for tex in [
        r"\colorbox{black}{x}",
        r"\htmlStyle{background-color:black;}{x}",
        r"\htmlStyle{color:red; Background : #000 ;font-size:2em}{\color{black}x}",
    ] {
        let boxed = drawn(tex).rgba;
        let (pixels, _) = boxed.as_chunks::<4>();
        assert!(pixels.contains(&[0, 0, 1, 255]), "{tex}");
        assert!(pixels.iter().any(|pixel| pixel[0] > 150), "{tex}");
    }
    assert_eq!(
        drawn(r"\Huge\fcolorbox{black}{red}{x}").rgba,
        drawn(r"\Huge\fcolorbox{#bbbebf}{red}{x}").rgba
    );
    for large in [
        r"\boxed{x}",
        r"\fcolorbox{black}{red}{x}",
        r"\begin{array}{|c:}x\end{array}",
    ] {
        let tex = format!(r"\htmlStyle{{font-size:4em;}}{{{large}}}");
        let lines = drawn(&tex).rgba;
        assert!(!lines.as_chunks::<4>().0.contains(&[0, 0, 0, 255]), "{tex}");
    }
    // It can still be seen through.
    let faint = drawn(r"\colorbox{#00000080}{}").rgba;
    let (pixels, _) = faint.as_chunks::<4>();
    assert!(pixels.iter().all(|pixel| pixel[0] < 5 && pixel[3] < 140));
    // A thick line is no color behind anything.
    let square = drawn(r"\rule{1em}{1em}").rgba;
    assert!(!square.as_chunks::<4>().0.contains(&[0, 0, 0, 255]));
}

#[test]
fn a_formula_of_only_space_is_a_gap() {
    for (tex, width) in [
        (r"\quad", 1.0),
        (r"\hspace{2em}", 2.0),
        (r"\phantom{\rule{3em}{1em}}", 3.0),
    ] {
        let gap = drawn_in(tex, false).expect(tex);
        assert!(
            (gap.size.width - width).abs() < 0.01,
            "{tex}: {:?}",
            gap.size
        );
        assert!(
            gap.rgba.iter().skip(3).step_by(4).all(|alpha| *alpha == 0),
            "{tex}"
        );
    }
}

#[test]
fn a_link_looks_like_its_text() {
    for (tex, same) in [
        (r"\href{https://a.b/x%20{y}#z_1}{x+y}", "{x+y}"),
        (r"a\href {b} {c}^2", "a{c}^2"),
        (r"\url{a_b%c|d}", r"\verb+a_b%c|d+"),
        (r"\text{see \href{a}{b}}", r"\text{see {b}}"),
        (r"\verb|\href{a}{b}|", r"\verb|\href{a}|\verb|{b}|"),
        // Made by a macro, without braces, and within a comment.
        (r"\def\a#1{\url{#1}}\a{b.c}", r"\verb|b.c|"),
        (r"\def\a{\href{b}}\a{x}", "x"),
        (r"\let\a\href\a{b}{x}", "x"),
        (r"\href{a}\alpha", r"\alpha"),
        ("a % \\href{b}\n{+c}", "a {+c}"),
    ] {
        assert!(drawn(tex).rgba == drawn(same).rgba, "{tex}");
    }
    refused(r"\href{a");
}

#[test]
fn what_stands_out_beside_the_formula_is_in_the_picture() {
    let width = |tex: &str| drawn(tex).size.width;
    for (tex, whole) in [
        (r"x\mathrlap{abc}", "xabc"),
        (r"\mathllap{abc}x", "abcx"),
        (r"\sum_{\mathclap{1\le i\le n}}", r"\sum_{1\le i\le n}"),
    ] {
        assert!((width(tex) - width(whole)).abs() < 0.3, "{tex}");
    }
    // What stands out by less than the margin takes no room.
    assert_eq!(width(r"x\mathrlap{\rule{0.05em}{1em}}"), width("x"));
}

#[test]
fn a_tag_stands_beside_the_formula_and_nothing_else_is_numbered() {
    assert!(drawn(r"x\tag{1}").size.width > 2.0);
    assert!(drawn(r"x\tag{1} % note").size.width > 2.0);
    for command in [r"\displaystyle", r"\color{red}", r"\large", r"\bf"] {
        let tex = format!(r"{command} x\tag{{1}}");
        assert!(drawn(&tex).size.width > 2.5, "{tex}");
        assert!(drawn_in(&tex, false).is_err(), "{tex}");
        let align = format!(r"\begin{{align}}a\\{tex}\end{{align}}");
        assert!(drawn(&align).size.width > 2.5, "{align}");
    }
    assert!(drawn(r"{x\tag{1}}\tag{2}").size.width > 4.0);
    // Before the formula or a full stop, beside an `\over`, and in an environment after a color or within another.
    for (tex, plain) in [
        (r"\tag{1} x", "x"),
        (r"x\tag{1}.", "x."),
        (r"\displaystyle x\tag{1}.", "x."),
        (r"a \over b\tag{1}", r"\frac{a}{b}"),
        (r"\tag{1} a \over b", r"\frac{a}{b}"),
        (
            r"\sum_{i=1}^n a \over b\tag{1}",
            r"\frac{\sum_{i=1}^n a}{b}",
        ),
        (
            r"\color{red}\begin{align}\displaystyle x\tag{1}\end{align}",
            "x",
        ),
        (
            r"\begin{align}\begin{split}\displaystyle x\tag{1}\end{split}\end{align}",
            "x",
        ),
        (
            r"\left\{\begin{aligned}\displaystyle x\tag{1}\end{aligned}\right.",
            r"\left\{x\right.",
        ),
    ] {
        let beside = drawn(tex).size.width - drawn(plain).size.width;
        assert!(beside > 2.0, "{tex}: {beside}");
    }
    assert!(drawn_in(r"\displaystyle x\tag{1}.", false).is_err());
    assert!(refused(r"x\tag{1}\tag{2}").contains("more than one tag"));
    let x = drawn("x").size;
    for environment in ["equation", "align", "gather", "multline", "multline*"] {
        let tex = format!(r"\begin{{{environment}}}x\end{{{environment}}}");
        assert!(drawn(&tex).size.width < 1.0, "{tex}");
    }
    assert!(drawn(r"\begin{alignat}{2}x\end{alignat}").size.width < 1.0);
    // Made by a macro, or beside a comment.
    for tex in [
        r"\def\a#1{\begin{#1}x\end{#1}}\a{align}",
        r"\let\a\begin\def\b{align}\a{\b}x\end{align}",
        "\\begin% note\n{align}x\\end{align}",
        "% \\verb|\n\\begin{align}x\\mathrlap{|}\\end{align}",
        r"\begin{align}\begin{multline}x\end{multline}\end{align}",
    ] {
        assert!(drawn(tex).size.width < 1.0, "{tex}");
    }
    // The `\\` ends a line, and what is after it is text.
    assert_eq!(
        drawn(r"\\begin{align}").size.width,
        drawn(r"\\ begin{align}").size.width
    );
    // What is within a `\verb` is shown as it is written.
    for (tex, same_width) in [
        (r"\verb|\begin{align}|", r"\verb|\begin{aligm}|"),
        (r"\verb*+\end{gather}+", r"\verb*+\end{gathem}+"),
    ] {
        assert_eq!(drawn(tex).size.width, drawn(same_width).size.width, "{tex}");
    }
    assert!(drawn(r"\verb|a|\begin{align}x\end{align}").size.width < 2.0);
    assert_eq!(drawn(r"x\label{e}").size, x);
    assert_eq!(drawn(r"\mbox{ab}").size, drawn(r"\text{ab}").size);
}

#[test]
fn a_comment_ends_with_its_line() {
    drawn("% note\nx");
    refused("% note x");
}

#[test]
fn a_space_can_end_the_formula() {
    assert!(drawn(r"x\ ").size.width > drawn("x").size.width);
    assert!(drawn("x\\ \n").size.width > drawn("x").size.width);
    refused(r"\frac{a}");
}

#[test]
fn mathematical_letters_are_where_the_plain_ones_are() {
    drawn(r"\text{größe}");
    // The fonts have these where the plain letters are.
    for (tex, plain) in [
        ("𝐱", r"\mathbf{x}"),
        ("𝑥", "x"),
        ("𝔸", r"\mathbb{A}"),
        (r"\mathbf{𝐱}", r"\mathbf{x}"),
        // Another font than the one for this letter.
        (r"\mathbf{𝑥}", r"\mathbf{x}"),
        (r"\mathcal{𝒜}", r"\mathcal{A}"),
    ] {
        assert!(drawn(tex).rgba == drawn(plain).rgba, "{tex}");
    }
    drawn(r"\text{a b}~c");
}

#[test]
fn too_long_too_wide_and_empty_formulas_are_errors() {
    assert!(refused(&"x".repeat(16 * 1024 + 1)).contains("too long"));
    assert!(refused(&"x".repeat(16 * 1024)).contains("too large"));
    assert!(refused(&"x".repeat(1_000)).contains("too large"));
    refused("");
}

/// A space of the same width takes the formula back to the width of the `x`, but the picture has all of the dashes.
#[test]
fn a_dashed_line_far_beyond_the_picture_is_an_error() {
    let dashed = |width: usize| {
        format!(
            r"\begin{{array}}{{c}}\hdashline\rule{{{width}em}}{{0em}}\end{{array}}\kern-{width}em x"
        )
    };
    drawn(&dashed(100));
    assert!(refused(&dashed(19_000)).contains("too large"));
}

#[test]
fn a_large_picture_gets_fewer_pixels() {
    let large = drawn(r"\rule{300em}{300em}");
    assert_eq!((large.width, large.height), (2_048, 2_048));
    let wide = drawn(r"\rule{300em}{1em}");
    assert_eq!(wide.width, 4_096);
}

/// `RaTeX` makes all of the columns, so a large number took all of the memory.
#[test]
fn an_alignat_cannot_have_more_than_99_columns() {
    let x = drawn(r"\begin{align}x\end{align}").size;
    for tex in [
        r"\begin{alignat}{99}x\end{alignat}",
        r"\begin{alignat*}{ 2 }x\end{alignat*}",
        r"\begin{alignedat}{}x\end{alignedat}",
    ] {
        assert_eq!(drawn(tex).size, x, "{tex}");
    }
    for tex in [
        r"\begin{alignat}{100}x\end{alignat}",
        r"\begin{alignat*}{99999999999}x\end{alignat*}",
        r"\def\n{99999}\begin{alignedat}{\n\n}x\end{alignedat}",
        r"\def\a#1{\begin{#1}{99999999999}x\end{#1}}\a{alignat}",
        "\\begin{align%\nat}{99999999999}x\\end{alignat}",
        r"\ce{$\begin{alignat}{99999999999}x\end{alignat}$}",
        // The `\begin` of the engine, which does not count them.
        r"\expandafter\let\expandafter\a\begin{x}\a{alignat}{100}x\end{alignat}",
        r"\noexpand\begin{alignat}{100}x\end{alignat}",
    ] {
        refused(tex);
    }
}

#[test]
fn a_last_row_that_ends_with_an_empty_cell_is_drawn() {
    for (tex, same) in [
        (
            r"\begin{pmatrix}a&b\\c&\end{pmatrix}",
            r"\begin{pmatrix}a&b\\c&{}\end{pmatrix}",
        ),
        (
            "\\begin{cases}a&b\\\\c& % d\n\\end{cases}",
            r"\begin{cases}a&b\\c&{}\end{cases}",
        ),
        (
            r"\begin{aligned}a&b\\&\end{aligned}",
            r"\begin{aligned}a&b\\{}&{}\end{aligned}",
        ),
        (
            r"\begin{matrix}a&\begin{matrix}b&\end{matrix}\end{matrix}",
            r"\begin{matrix}a&\begin{matrix}b&{}\end{matrix}\end{matrix}",
        ),
        // A label is nothing to see.
        (
            r"\begin{align}a&=b\\c&\label{eq:1}\end{align}",
            r"\begin{align}a&=b\\c&{}\end{align}",
        ),
        // These have no comment in them.
        (
            r"\begin{matrix}\verb|%|&b\\c&\end{matrix}",
            r"\begin{matrix}\verb|%|&b\\c&{}\end{matrix}",
        ),
        (
            r"\begin{matrix}\href{https://a.b/c%20d}{a}&b\\c&\end{matrix}",
            r"\begin{matrix}a&b\\c&{}\end{matrix}",
        ),
        // Braces can be in the braces.
        (
            r"\begin{align}a&=b\\c&\label{x{y}z}\end{align}",
            r"\begin{align}a&=b\\c&{}\end{align}",
        ),
        (
            r"\begin{matrix}\href{https://a.b/{c}\}%20d}{a}&b\\c&\end{matrix}",
            r"\begin{matrix}a&b\\c&{}\end{matrix}",
        ),
        // Nor can these be seen.
        (
            r"\begin{matrix}a&b\\c&\relax\end{matrix}",
            r"\begin{matrix}a&b\\c&{}\end{matrix}",
        ),
        (
            r"\begin{matrix}a&b\\c&\ce{} \pu { {} }\end{matrix}",
            r"\begin{matrix}a&b\\c&{}\end{matrix}",
        ),
    ] {
        assert!(drawn(tex).rgba == drawn(same).rgba, "{tex}");
    }
    // Without a `&` it is only a line break too many. The last one here is in a comment.
    let one = drawn(r"\begin{matrix}a\end{matrix}");
    for tex in [
        r"\begin{matrix}a\\\end{matrix}",
        "\\begin{matrix}a\\\\ % &\n\\end{matrix}",
    ] {
        assert!(drawn(tex).rgba == one.rgba, "{tex}");
    }
    // Code is drawn as it is written.
    let code = drawn(r"\verb|&\end{matrix}|");
    let same = drawn(r"\verb|&|\verb|\end{matrix}|");
    assert!(code.rgba == same.rgba, "it has no braces of its own");
    let tex = r"\begin{matrix}a\\\&\end{matrix}";
    let same = drawn(r"\begin{matrix}a\\{\&}\end{matrix}");
    assert!(drawn(tex).rgba == same.rgba, "{tex}");
}

/// `RaTeX` compares the names of an environment only after it has made the columns, so these have to fail before that.
#[test]
fn the_columns_of_an_alignat_cannot_be_changed_after_they_are_counted() {
    let end = r"\end{alignat}";
    for tex in [
        // A letter that is a macro too.
        format!(r"\def q{{alignat}}\begin{{\noexpand q}}{{100}}x{end}"),
        // A macro gets the `\begin` that these have expanded.
        format!(r"\let\dotso\@firstoftwo\dots\begin{{x}}{{alignat}}{{100}}x{end}"),
        format!(r"\Braket{{\def\b#1#2{{#1{{alignat}}{{100}}x{end}}}\b\begin{{x}}}}"),
        format!(r"\Set{{\def\b#1#2{{#1{{alignat}}{{100}}x{end}}}\b\begin{{x}}}}"),
        format!(r"\edef\a#1{{\begin}}{{#1}}\a{{alignat}}{{100}}x{end}"),
        format!(r"\global\edef\a#1{{\begin}}{{#1}}\a{{alignat}}{{100}}x{end}"),
        format!(r"\xdef\a#1{{\begin}}{{#1}}\a{{alignat}}{{100}}x{end}"),
        // The 2 of the `²` takes what belongs to the `\begin` after it.
        format!(r"\let2\char x²\begin{{alignat}}{{1}}}}{{alignat}}{{100}}x{end}"),
        format!(r"\def2{{\let\b}}x²\begin{{x}}}}{{alignat}}{{100}}x{end}"),
        format!(r"\def2{{\def\b}}x₂\begin{{x}}}}{{alignat}}{{100}}x{end}"),
        format!(r"\def β{{\let\b}}xᵦ\begin{{x}}}}{{alignat}}{{100}}x{end}"),
        // Here only the name of the environment makes the 2 a macro.
        format!(r"x²\begin{{\renewcommand2{{\let\b}}x}}}}{{alignat}}{{100}}x{end}"),
        // The name gets a brace from what is after it, and the box takes it as its content.
        format!(r"\raisebox1em\begin\bra@set{{{{alignat}}{{100}}x}}xxxx{{\let\b}}{end}"),
        r"\def 1{100}\begin{alignat}{\noexpand 1}x\end{alignat}".to_owned(),
    ] {
        let why = refused(&tex);
        assert!(!why.contains("Mismatch"), "{tex}: {why}");
    }
    for tex in [
        r"x²\begin{alignat}{2}x&y\end{alignat}",
        r"\dots\begin{alignat}{2}x&y\end{alignat}",
        r"\begin{align}x&\dots\end{align}",
        r"\Braket{x|\begin{matrix}1&2\end{matrix}}",
        r"\Set{x|\begin{align}1&2\end{align}}",
    ] {
        drawn(tex);
    }
}

#[test]
fn deep_formulas_end() {
    with_large_stack(|| {
        for command in [r"\frac{1}{", r"\sqrt{"] {
            for depth in [31, 32, 33, 2_000] {
                let tex = command.repeat(depth) + "x" + &"}".repeat(depth);
                let is_drawn = drawn_in(&tex, true).is_ok();
                assert!(is_drawn || depth > 31, "{command} {depth}");
                assert!(!is_drawn || depth < 2_000, "{command} {depth}");
            }
        }
    });
}

#[test]
fn more_than_500_stretched_pieces_are_too_many() {
    let braces = |n: usize| counted(&r"\overbrace{}".repeat(n));
    assert!(!braces(MAX_STRETCHED).is_too_much());
    assert!(braces(MAX_STRETCHED + 1).is_too_much());
    let bold = |n: usize| counted(&format!(r"\pmb{{{}}}", r"\overbrace{}".repeat(n)));
    assert!(!bold(250).is_too_much());
    assert!(bold(251).is_too_much());
}

#[test]
fn only_wide_accents_stretch() {
    for tex in [r"\hat{a}", r"\vec{x}", r"\text{\'e}"] {
        assert_eq!(counted(tex).stretched, 0, "{tex}");
    }
    for tex in [
        r"\widehat{x}",
        r"\overrightarrow{x}",
        r"\utilde{x}",
        r"\underbracket{x}",
        r"\xrightarrow{x}",
    ] {
        assert_eq!(counted(tex).stretched, 1, "{tex}");
    }
}

/// Every kind of node that can hold another, with `#` where that is. Then how often what is there counts, and how many
/// pieces of its own stretch.
const HOLDERS: &[(&str, usize, usize)] = &[
    (r"\def\a{#}\a", 1, 0),
    (r"{#}", 1, 0),
    (r"{#}^2", 1, 0),
    (r"x^{#}", 1, 0),
    (r"x_{#}", 1, 0),
    (r"\frac{#}{x}", 1, 0),
    (r"\frac{x}{#}", 1, 0),
    (r"\sqrt{#}", 1, 0),
    (r"\sqrt[#]{x}", 1, 0),
    (r"\hat{#}", 1, 0),
    (r"\widehat{#}", 1, 1),
    (r"\utilde{#}", 1, 1),
    (r"\mathop{#}", 1, 0),
    (r"\operatorname{#}", 1, 0),
    (r"\mathbf{#}", 1, 0),
    (r"\text{$#$}", 1, 0),
    (r"\color{red}#", 1, 0),
    (r"\textcolor{red}{#}", 1, 0),
    (r"\scriptstyle #", 1, 0),
    (r"\large #", 1, 0),
    (r"\left(#\right)", 1, 0),
    (r"\overline{#}", 1, 0),
    (r"\underline{#}", 1, 0),
    (r"\phantom{#}", 1, 0),
    (r"\vphantom{#}", 1, 0),
    (r"\smash{#}", 1, 0),
    (r"\mathbin{#}", 1, 0),
    (r"\begin{matrix}x&#\end{matrix}", 1, 0),
    (r"\begin{align*}x\tag{$#$}\end{align*}", 1, 0),
    (r"\href{a}{#}", 1, 0),
    (r"\hbox{$#$}", 1, 0),
    (r"\underbrace{#}", 1, 1),
    (r"\cancel{#}", 1, 0),
    (r"\mathllap{#}", 1, 0),
    (r"\mathchoice{#}{}{}{}", 1, 0),
    (r"\mathchoice{}{#}{}{}", 1, 0),
    (r"\mathchoice{}{}{#}{}", 1, 0),
    (r"\mathchoice{}{}{}{#}", 1, 0),
    (r"\raisebox{1em}{$#$}", 1, 0),
    (r"\vcenter{#}", 1, 0),
    (r"\xrightarrow{#}", 1, 1),
    (r"\xrightarrow[#]{}", 1, 1),
    (r"\pmb{#}", 2, 0),
    (r"\pmb{\pmb{#}}", 4, 0),
    (r"x\tag{$#$}", 1, 0),
    (r"\htmlStyle{color:red;}{#}", 1, 0),
    (r"\html@mathml{#}{}", 1, 0),
    (r"\html@mathml{}{#}", 1, 0),
    (r"\begin{CD}A@>#>>B\end{CD}", 2, 1),
    (r"\begin{CD}A@>>#>B\end{CD}", 2, 1),
    (r"\begin{prooftree}\AxiomC{#}\end{prooftree}", 1, 0),
    (
        r"\begin{prooftree}\AxiomC{#}\UnaryInfC{x}\end{prooftree}",
        1,
        0,
    ),
    (
        r"\begin{prooftree}\AxiomC{x}\LeftLabel{#}\UnaryInfC{x}\end{prooftree}",
        1,
        0,
    ),
    (
        r"\begin{prooftree}\AxiomC{x}\RightLabel{#}\UnaryInfC{x}\end{prooftree}",
        1,
        0,
    ),
];

#[test]
fn what_is_within_every_kind_of_node_counts() {
    let braces = |n: usize| r"\overbrace{}".repeat(n);
    for (holder, weight, own) in HOLDERS {
        let few = counted(&holder.replace('#', &braces(40)));
        assert_eq!(few.stretched, 40 * weight + own, "{holder}");
        let many = counted(&holder.replace('#', &braces(501)));
        assert!(many.is_too_much(), "{holder}");
    }
}

#[test]
fn pieces_are_counted_with_the_copies_of_pmb() {
    assert_eq!(counted(&matrix(50, 60, "x")).pieces, 9_001);
    assert!(!counted(&matrix(50, 60, "x")).is_too_much());

    let bars = r"\left\|\rule{0em}{9em}\right\|";
    let bold = r"\pmb{".repeat(14) + bars + &"}".repeat(14);
    assert!(counted(&bold).pieces > MAX_PIECES);
    assert!(refused(&bold).contains("too many"));

    let letters = format!(
        r"\def\a{{{}}}\def\b{{{}}}",
        "x".repeat(200),
        r"\a".repeat(200)
    );
    let nested = letters + &r"\left(\middle|".repeat(30) + r"\b" + &r"\right)".repeat(30);
    assert!(counted(&nested).pieces > MAX_PIECES);
}

/// The engine lays out the labels of these arrows twice, so each level doubles the time: 16 took 6 seconds.
#[test]
fn nested_diagrams_are_too_many_pieces() {
    let nested = |levels: usize| {
        let names: Vec<_> = ('a'..='z').map(|name| format!(r"\{name}")).collect();
        let diagrams: Vec<_> = names
            .windows(2)
            .take(levels)
            .map(|pair| {
                let (inner, outer) = (&pair[0], &pair[1]);
                format!(r"\def{outer}{{\begin{{CD}}A@>{inner}>>B\end{{CD}}}}")
            })
            .collect();
        format!(r"\def\a{{x}}{}{}", diagrams.concat(), names[levels])
    };
    drawn(&nested(3));
    assert!(refused(&nested(16)).contains("too many"));
}

#[test]
fn large_formulas_are_drawn_up_to_the_limits() {
    drawn(&matrix(5, 10, &r"\overbrace{}".repeat(10)));
    let arrows = matrix(5, 10, &r"\overleftrightarrow{}".repeat(10));
    assert!(refused(&arrows).contains("too much memory"));
    drawn(&matrix(50, 60, "x"));
    drawn(&matrix(50, 100, "x"));
    assert!(refused(&matrix(51, 100, "x")).contains("too many"));

    let row = format!(r"\def\r{{{}\\}}", "&".repeat(129));
    let empty = format!(r"{row}\begin{{matrix}}{}\end{{matrix}}", r"\r".repeat(150));
    // Drawn or not, it does not panic.
    let _ = drawn_in(&empty, true);
}

/// Each thing as large as the picture takes about as long as an area of that size, and a macro makes thousands of them
/// from a short text.
#[test]
fn nothing_can_cover_the_picture_more_than_100_times() {
    let areas = |count: usize| r"\rule{9em}{9em}\kern-9em".repeat(count);
    drawn(&areas(90));
    let large = |tex: &str| format!(r"\htmlStyle{{font-size:9em;}}{{{}}}", tex.repeat(150));
    for tex in [
        areas(110),
        // A size below zero does not make room for others.
        r"\rule{9em}{9em}\rule{-9em}{9em}".repeat(110),
        r"\rule{9em}{9em}\kern-9em\rule{9em}{-9em}\kern-9em".repeat(110),
        r"\cancel{\phantom{\rule{9em}{9em}}}\kern-9em".repeat(150),
        r"\angl{\phantom{\rule{9em}{9em}}}\kern-9em".repeat(150),
        large(r"\mathrlap{M}"),
        large(r"\mathrlap{\oiint}"),
    ] {
        let why = refused(&tex);
        assert!(why.contains("too much to paint"), "{tex}: {why}");
    }
    // Side by side, they cover it once.
    drawn(&r"\rule{1em}{1em}".repeat(300));
    let cells = matrix(20, 20, r"\colorbox{red}{\colorbox{blue}{x}}");
    drawn(&cells);
}

/// Up to 40 pieces of TeX, one after the other.
fn random_tex() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "x",
        "1",
        "+",
        "{",
        "}",
        "^",
        "_",
        "&",
        r"\\",
        " ",
        "%",
        "\n",
        "$",
        "#1",
        "é",
        "日",
        r"\frac",
        r"\frac{",
        r"\sqrt",
        r"\sqrt[",
        "]",
        r"\left(",
        r"\right)",
        r"\middle|",
        r"\overbrace{",
        r"\widehat{",
        r"\xrightarrow{",
        r"\pmb{",
        r"\text{",
        r"\mbox{",
        r"\label{",
        r"\color{red}",
        r"\displaystyle",
        r"\over",
        r"\href{a}",
        r"\url{",
        r"\hline",
        r"\sum",
        r"\ce{",
        r"\pu{",
        r"\kern",
        "-5em",
        r"\rule{1em}{",
        r"\raisebox{",
        r"\tag{1}",
        r"\def\a{",
        r"\a",
        r"\begin",
        r"\end",
        r"\begin{align}",
        r"\end{align}",
        r"\begin{matrix}",
        r"\end{matrix}",
        r"\begin{cases}",
        r"\end{cases}",
        r"\begin{array}{c|c}",
        r"\end{array}",
        r"\begin{multline}",
        r"\end{multline}",
    ]);
    prop::collection::vec(piece, 0..=40).prop_map(|pieces| pieces.concat())
}

#[test]
fn random_tex_never_panics() {
    with_large_stack(|| {
        proptest!(ProptestConfig::with_cases(2_000), |(tex in random_tex(), is_display: bool)| {
            if let Ok(bitmap) = drawn_in(&tex, is_display) {
                let pixels = bitmap.width as usize * bitmap.height as usize;
                prop_assert_eq!(bitmap.rgba.len(), pixels * 4);
            }
        });
    });
}
