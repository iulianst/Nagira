//! Whether the parts of a formula are found where they are drawn, and whether its picture stays the same for that.

mod grid;
mod random;

use nagira_markdown::tex::{PartId, Tex, commands};
use ratex_parser::functions::FUNCTIONS;
use rune::Color;

use super::super::tests::scripts::with_arguments;
use super::super::{draw, draw_open, has_letters, laid_out};
use super::are_same;
use crate::math::{Bitmap, Look, Places, Rect};

fn look() -> Look {
    Look::new(30.0, Color::srgb_u8(187, 190, 191))
}

fn open(tex: &str, is_display: bool) -> Result<(Bitmap, Option<Places>), String> {
    draw_open(tex, Tex::read(tex).as_ref(), is_display, look())
}

/// The parts of `tex`, which has to have places in both styles, and its places in the large one.
fn places(tex: &str) -> (Tex, Places) {
    let [large, _] = [true, false].map(|is_display| {
        let (_, places) = open(tex, is_display).unwrap_or_else(|why| panic!("{tex}: {why}"));
        places.unwrap_or_else(|| panic!("{tex} has no places"))
    });
    (Tex::read(tex).expect("it is read"), large)
}

/// The places of the parts of `tex` that are `own`, from left to right in the source.
fn places_of(tex: &str, own: &str) -> Vec<Rect> {
    let (read, places) = places(tex);
    let parts = read.parts().iter().zip(&places.parts);
    let parts =
        parts.filter(|(part, _)| &tex[part.range.start as usize..part.range.end as usize] == own);
    let found: Option<Vec<_>> = parts.map(|(_, place)| *place).collect();
    let found = found.unwrap_or_else(|| panic!("{own} of {tex} has no place"));
    assert!(!found.is_empty(), "{tex} has no {own}");
    found
}

fn place_of(tex: &str, own: &str) -> Rect {
    places_of(tex, own)[0]
}

fn is_same_picture(one: &Bitmap, other: &Bitmap) -> bool {
    one.size == other.size && one.width == other.width && one.rgba == other.rgba
}

fn has_empty_box(read: &Tex) -> bool {
    let is_hidden = |id: &PartId| read.is_hidden(&read.parts()[id.index()]);
    let mut boxes = read.boxes().iter();
    boxes.any(|within| within.parts.iter().all(is_hidden))
}

/// The formulas of the corpus that the reader reads.
fn corpus() -> impl Iterator<Item = &'static str> {
    let lines = include_str!("../../corpus.txt").lines();
    lines.filter(|tex| !tex.starts_with("# ") && Tex::read(tex).is_some())
}

/// The engine chooses dots, room and limits by what is beside them, which a mark could hide. A color can look like a
/// mark. And these letters are not in the `KaTeX` fonts.
const WITH_CARE: [&str; 42] = [
    r"a_1 + \dots + a_n",
    r"x_1, \cdots, x_n",
    r"f \colon A \to B",
    r"\sum\limits_{i}^{n} i",
    r"\textcolor{#000002}{a} + b",
    r"\colorbox{#000002}{a} + \fcolorbox{#000001}{#000003}{b}",
    r"\color{#000002} a + b",
    r"\colorbox{lightgray}{a} + \fcolorbox{red}{violet}{b}",
    r"\begin{pmatrix}\colorbox{violet}{a} & b\end{pmatrix}",
    r"\color{red} \sum x \color{red}\int",
    r"a \dotsb b \dotsc c \dotsi d \dotsm e \dotso f \dots",
    r"\int \dots \int, \dots",
    r"\int\nolimits_0^1 \int\limits_0^1",
    r"\mathbf{a+b}^2 \bm{x_1'^2} \mathrm{a{b}c}",
    r"\operatorname{a b^2} \operatorname*{max}_x",
    r"\overset{!}{=} + \underset{k}{\sum} + \overset{a}{b+c}",
    r"\pmb{a+b} \pmb+",
    r"x'' + x'^2 + f'_1(x)",
    r"\left(\frac12\middle|x^2\right)^2",
    r"a \mod b \pmod{n}^2",
    r"a \equiv b \pmod{2k+1}, c",
    r"5 \mod{3} = 2 \pod{n}",
    r"a \bmod n \pmod{\frac12}",
    r"^2 x {a}_1 y",
    r"\not= \not\in \big( \Bigg]",
    "ж^2 + ș",
    r"\frac{я}{日本}",
    r"\text{если } x",
    r"\hat{ж}",
    r"\text{ab €}",
    r"\text{5 \S 3, M\ae b, a \dots b}",
    "\\textbf{\\S 3 Stra\\ss e \\dag % c\na}",
    r"\slashed{D}\psi + \slashed{\partial} + \slashed{k} + \slashed{p}",
    r"\slashed{f} \slashed{A_1} \slashed{\mathbf{A}} \slashed{ab}",
    r"T_{\rm eff}^{\bf 2} \overset{\rm def}{=} \left(\rm a + b\right) \sum_{f\colon X\to Y} f",
    r"\underset{x}{\max} f + \overset{?}{\ne} \underset{x}{\nleqq} y \cancel{\infin} \cancel{\sin x}",
    "\\textbf{it's ``so'' a--b---c -%\n-}",
    r"\textbf{Français été} \operatorname{Mín} \mathbf{é\infin}",
    r"\boldsymbol{\hat{\beta}_1'} \mathbf{\frac{a}{b}^2 \underbrace{x}}",
    r"\mathbf{\sin^2 x + \sum\limits_a^b x - \big(a\big)^2} {\rm \ln_2 x}",
    r"\bm{\mathcal{F}_t'} \boldsymbol{\mathcal{N}_i^2} \mathrm{\mathit{v}_{max}} {\rm \mathit{V}_1}",
    r"\frac{\,}{x} + y_{\ } \widehat{\,} \left(\,\middle|\quad\right) \operatorname{\,} \xrightarrow[\,]{\ }",
];

#[test]
fn the_marked_drawing_is_the_same() {
    let formulas = WITH_CARE.into_iter().chain(corpus());
    let formulas = formulas.filter(|tex| !tex.starts_with(r"\ce") && !tex.starts_with(r"\pu"));
    for tex in formulas.filter(|tex| has_letters(tex)) {
        for is_display in [true, false] {
            let (picture, places) =
                open(tex, is_display).unwrap_or_else(|why| panic!("{tex}: {why}"));
            assert!(places.is_some(), "{tex} has no places");
            let plain = draw(tex, is_display, look()).unwrap_or_else(|why| panic!("{tex}: {why}"));
            // An empty cell gets a square.
            let has_square = Tex::read(tex).is_some_and(|read| has_empty_box(&read));
            assert!(has_square || is_same_picture(&picture, &plain), "{tex}");
        }
    }
}

#[test]
fn at_least_47_have_places() {
    let mut count = 0;
    let mut found = 0;
    for tex in corpus() {
        count += 1;
        let has_places = |is_display| matches!(open(tex, is_display), Ok((_, Some(_))));
        found += usize::from(has_places(true) && has_places(false));
    }
    assert_eq!(count, 49);
    let least = if cfg!(feature = "mhchem") { 47 } else { 45 };
    assert!(found >= least, "only {found}");
}

/// They are drawn as in Read mode.
#[test]
fn what_the_reader_does_not_know_has_no_places() {
    let deep = |levels: usize| format!("{}x{}", "{".repeat(levels), "}".repeat(levels));
    for tex in ["x²", r"\htmlStyle{color:red}{x}", &deep(16)] {
        let (picture, places) = open(tex, true).unwrap_or_else(|why| panic!("{tex}: {why}"));
        assert_eq!(places, None, "{tex}");
        let plain = draw(tex, true, look()).expect("it is drawn");
        assert!(is_same_picture(&picture, &plain), "{tex}");
    }
    assert!(open(&deep(14), true).expect("it is drawn").1.is_some());
    for tex in [
        r"\unknowncommand{x}",
        r"\frac{a}{",
        &"x".repeat(16 * 1024 + 1),
    ] {
        assert_eq!(open(tex, true).err(), draw(tex, true, look()).err());
        assert!(open(tex, true).is_err());
    }
}

#[test]
fn the_reader_knows_the_engine() {
    let mut wrong = Vec::new();
    for (name, count) in commands() {
        if let Some(known) = FUNCTIONS.get(name) {
            // The engine has the bracket of `\big` as an argument too.
            assert_eq!(count, known.num_args, "{name}");
        }
        for tex in [
            with_arguments(name, count),
            format!("a{}b", with_arguments(name, count) + " "),
            format!("+{}^2-", with_arguments(name, count)),
        ] {
            let is_read = Tex::read(&tex).is_some();
            if !is_read || draw(&tex, true, look()).is_err() {
                continue;
            }
            if !matches!(open(&tex, true), Ok((_, Some(_)))) {
                wrong.push(tex);
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} have no places: {wrong:?}",
        wrong.len()
    );
}

#[test]
fn only_the_same_drawing_is_the_same() {
    let list = |tex: &str| laid_out(tex, true).expect("it is laid out").0;
    assert!(are_same(&list("a+b"), &list(r"\textcolor{red}{a}+b")));
    for other in [
        "a+c",
        "a-b",
        r"a+b\,",
        r"\mathbf{a}+b",
        "a{+}b",
        "{a+b}^2",
        "a+",
        r"\sqrt{a}",
    ] {
        assert!(!are_same(&list("a+b"), &list(other)), "{other}");
    }
    assert!(!are_same(
        &list(r"\left(\frac12\right)"),
        &list(r"\left[\frac12\right]")
    ));
}

/// The commands that have letters of their own font are drawn in order, and so are these.
#[test]
fn letters_are_found_in_their_order() {
    for tex in [
        "abc",
        r"\mathbf{abc}",
        r"\mathrm{ab{c}}",
        r"\textbf{abc}",
        r"\textit{a b c}",
        r"a\bf bc",
        r"\cancel{a}bc",
        r"\cancel{abc}",
        r"a \colon bc",
        r"\bm{a_bc}",
        r"\operatorname{abc}",
        r"\overset{x}{abc}",
        r"\underset{x}{a}bc",
        r"\text{abc}",
        r"\frac{x}{\mathbb{a}bc}",
        r"\textcolor{red}{x}abc",
        r"\slashed{a}b\slashed{c}",
        r"\text{\S a\dag b\S c}",
        r"\textbf{aébéc}",
        r"\mathbf{\hat{a}_bc}",
        r"\mathbf{\mathit{a}_bc}",
        r"\left(a\rm bc\right)",
        r"x_{\rm abc}",
        r"x_{a\colon bc}",
        r"\left(a\colon bc\right)",
        r"\slashed{f}\,abc",
        r"\slashed{abc}",
    ] {
        let [a, b, c] = ["a", "b", "c"].map(|letter| place_of(tex, letter));
        assert!(
            a.right <= b.left + 0.2 && b.right <= c.left + 0.2,
            "{tex}: {a:?} {b:?} {c:?}"
        );
        for letter in [a, b, c] {
            assert!(
                letter.right > letter.left && letter.bottom > letter.top,
                "{tex}"
            );
        }
    }
    // What the engine draws for the part itself is not of the letters.
    assert!(place_of(r"\cancel{a}", "a").bottom <= 1e-6);
    // The engine draws the power first, also where it is behind the index.
    let [base, index, power] = ["a", "b", "c"].map(|letter| place_of(r"\mathbf{a_b^c}", letter));
    assert!(power.bottom < index.top && base.right <= index.left + 0.1);
}

#[test]
fn a_part_has_the_room_of_its_letters() {
    let letter = place_of("x", "x");
    let [left, top, right, bottom] = [letter.left, letter.top, letter.right, letter.bottom];
    assert_eq!([left, bottom], [0.0, 0.0]);
    assert!(
        (0.5..0.6).contains(&right) && (-0.45..-0.42).contains(&top),
        "{letter:?}"
    );
    // A borrowed one has it from its outline.
    let borrowed = place_of("xж", "ж");
    assert!((borrowed.left - right).abs() < 1e-6 && borrowed.right > borrowed.left + 0.3);
    // Its base is not in the place of the scripts, and they are not in that of the base.
    for scripts in ["^2", "'", "''", "'^2", "_1^2"] {
        let tex = format!("x{scripts}");
        assert_eq!(place_of(&tex, "x"), letter, "{scripts}");
        assert!(place_of(&tex, scripts).left >= right - 0.05, "{scripts}");
    }
    let limits = place_of(r"\sum_{i}^{n}", r"_{i}^{n}");
    let sum = place_of(r"\sum_{i}^{n}", r"\sum");
    assert!(limits.top < sum.top && limits.bottom > sum.bottom);
    // A fraction has the place of all of it.
    let fraction = place_of(r"\frac{a}{b}", r"\frac{a}{b}");
    let [above, below] = ["a", "b"].map(|letter| place_of(r"\frac{a}{b}", letter));
    assert!(fraction.top <= above.top && fraction.bottom >= below.bottom);
}

/// Such signs share a mark, and that must not be the one of the letter before them.
#[test]
fn a_base_has_no_place_of_its_scripts() {
    let letter = place_of("x", "x");
    for tex in [r"x_{\rm eff}", r"x^{\bf T}", r"x_{a\colon b}"] {
        let (_, places) = places(tex);
        assert_eq!(places.parts[0], Some(letter), "{tex}");
        let script = places.boxes[1];
        assert!(
            script.left >= letter.right - 0.05 && script.right > script.left + 0.2,
            "{tex}: {script:?}"
        );
    }
}

/// These are drawn as more than one letter.
#[test]
fn a_word_in_a_box_has_its_place() {
    for (tex, word) in [
        (r"\underset{x}{\max}", r"\max"),
        (r"\overset{x}{\lim}", r"\lim"),
        (r"\overset{?}{\ne}", r"\ne"),
        (r"\overset{?}{é}", "é"),
        (r"\cancel{\sin}", r"\sin"),
        (r"\operatorname{é}", "é"),
        (r"\mathbf{é}", "é"),
    ] {
        let place = place_of(tex, word);
        let within = *places(tex).1.boxes.last().expect("it has boxes");
        assert!(
            place.right > place.left + 0.3
                && within.left <= place.left
                && within.right >= place.right,
            "{tex}: {place:?} {within:?}"
        );
    }
}

#[test]
fn each_box_has_its_place() {
    let boxes = |tex: &str| places(tex).1.boxes;
    // The caret in the power is higher than the one behind it.
    let all = boxes("x^2");
    assert!(
        all[1].bottom < all[0].bottom && all[1].left >= 0.5,
        "{all:?}"
    );
    let all = boxes(r"\frac{a}{b}");
    assert!(all[1].bottom <= all[2].top + 0.3, "{all:?}");
    // A power has the size of its letters, also where a fraction is before them.
    let all = boxes(r"x^{\frac{a}{b}c}");
    assert!(
        all[1].bottom - all[1].top < 1.6 && all[1].left > 0.5,
        "{all:?}"
    );
    // What is over a letter does not lift the caret.
    for (tex, letter) in [
        (r"\frac{\hat{A}}{2}", 2),
        (r"\frac{\overset{a}{b}}{2}", 3),
        (r"\frac{\stackrel{a}{b}}{2}", 3),
        (r"\frac{\sqrt[3]{x}}{2}", 3),
        (r"\frac{\'{E}}{2}", 2),
        (r"\frac{\mathbf{x}'}{2}", 2),
    ] {
        let all = boxes(tex);
        assert!(all[1].bottom >= all[letter].bottom, "{tex}: {all:?}");
    }
    // All of these are empty, and have a square, a letter or nothing.
    for tex in [
        "",
        r"\frac{}{}",
        "x^{}",
        "x_{}^{}",
        r"\sqrt[]{}",
        r"\left(\right)",
        r"\hat{}",
        "{}",
        "{ }",
        "{%c\n}",
        r"\text{}",
        r"a\text{}b",
        r"\frac{\text{}}{2}",
        r"\mathbf{}",
        r"\operatorname{}",
        r"\overset{}{}",
        r"\pmb{}",
        r"\mathbf{a^{}}",
        r"\sum_{}^{}",
        r"\xrightarrow[]{}",
        r"\sum\limits_{}",
        r"\left(\middle|\right)",
        r"\mod{}",
        r"\underbrace{}_{}",
        r"\boxed{}",
        r"\overline{}",
    ] {
        let (read, places) = places(tex);
        assert_eq!(places.boxes.len(), read.boxes().len());
        for (within, place) in read.boxes().iter().zip(&places.boxes) {
            let height = place.bottom - place.top;
            assert!((0.3..5.0).contains(&height), "{tex}: {within:?} {place:?}");
            // Nothing can be seen in an empty text.
            let has_width = place.right > place.left || tex.contains(r"\text{}");
            assert!(has_width, "{tex}: {within:?} {place:?}");
        }
    }
    // The caret in nothing stands where it is written.
    let all = boxes(r"a\text{}b");
    assert!((all[1].left - place_of(r"a\text{}b", "a").right).abs() < 1e-6);
    let all = boxes(r"\frac{\text{}}{2}x");
    assert!(
        all[2].left < 0.7 && all[2].bottom <= all[3].top + 0.4,
        "{all:?}"
    );
    // It does not change the picture.
    for tex in [
        r"a\text{}b",
        r"x^{\text{}}+\textbf{}",
        r"\frac{\text{}}{2}",
        r"a\hspace{-3em}\text{}\hspace{3em}b",
        r"a\hspace{3em}\text{}\hspace{-3em}b",
        r"\smash{a\raisebox{3em}{}}",
        r"\mathrlap{a}\!\text{}",
    ] {
        let (picture, _) = open(tex, true).expect("it is drawn");
        let plain = draw(tex, true, look()).expect("it is drawn");
        assert!(is_same_picture(&picture, &plain), "{tex}");
    }
}

/// Nothing is drawn in such a box, but the caret can stand there.
#[test]
fn a_box_with_only_space_has_its_place() {
    // Each time the box is before the `x`, above it or below it.
    for tex in [
        r"a + \frac{\,}{x}",
        r"a + \frac{x}{\ }",
        r"a + \frac{\rm\,}{x}",
        r"a + \frac{{\,}}{x}",
        r"a + \binom{\quad}{x}",
        r"a + \underset{\,}{x}",
        r"a + \sum_{\,}^{x} b",
        r"a + \sqrt[\,]{x}",
    ] {
        let (read, places) = places(tex);
        let owner = read.parts().iter().zip(&places.parts);
        let mut owner = owner.filter(|(part, _)| part.boxes.len() == 2);
        let (part, place) = owner.next().expect("it has two boxes");
        let place = place.expect("it is drawn");
        let [one, other] = [0, 1].map(|index| places.boxes[part.boxes[index].index()]);
        for within in [one, other] {
            assert!(
                within.left >= place.left - 0.2
                    && within.right <= place.right + 0.2
                    && within.right > within.left,
                "{tex}: {within:?} {place:?}"
            );
        }
        let is_root = tex.contains("sqrt");
        assert!(
            is_root || (one.top - other.top).abs() > 0.4,
            "{tex}: {one:?} {other:?}"
        );
    }
    let power = places(r"x^{\,} + 1").1.boxes[1];
    assert!(
        power.left >= 0.5 && power.bottom < 0.0 && power.right > power.left,
        "{power:?}"
    );
    // The braces of these are on the line of the formula.
    for tex in [r"{\,}", r"\hat{\,}", r"\vec{\,}", r"\mathop{\;}"] {
        for within in places(tex).1.boxes {
            assert!(within.bottom - within.top >= 1.0, "{tex}: {within:?}");
        }
    }
}

/// A size below zero can make a line go to the left, or up.
#[test]
fn a_place_begins_at_its_left_and_its_top() {
    for tex in [r"x\overline{\!}", r"x\rule{1em}{-1em}"] {
        let (_, places) = places(tex);
        for place in places.parts.iter().flatten().chain(&places.boxes) {
            let is_right = place.left <= place.right && place.top <= place.bottom;
            assert!(is_right, "{tex}: {place:?}");
        }
    }
}

/// A square is drawn only while the formula is open.
#[test]
fn an_empty_box_has_a_square() {
    let (with_square, _) = open("x^{}", true).expect("it is drawn");
    let plain = draw("x^{}", true, look()).expect("it is drawn");
    assert!(with_square.size.width > plain.size.width + 0.3);
    let square = draw(r"x^{\square}", true, look()).expect("it is drawn");
    assert!(is_same_picture(&with_square, &square));
}

/// The squares can be too much to paint, or make the formula too large.
#[test]
fn a_formula_without_room_for_squares_is_drawn_without_them() {
    for tex in [
        r"\mathrlap{{}}".repeat(200) + "x",
        "x".to_owned() + &r"{}".repeat(600),
    ] {
        let (picture, places) = open(&tex, true).expect("it is drawn");
        assert_eq!(places, None);
        let plain = draw(&tex, true, look()).expect("it is drawn");
        assert!(is_same_picture(&picture, &plain));
    }
}

/// What is left of the start of the formula is in the picture too, and the places count from its left.
#[test]
fn places_count_from_the_left_of_the_picture() {
    let tex = r"\mathclap{abcdef}x";
    assert!(place_of(tex, "a").left.abs() < 0.1);
    let tex = r"\sum_{\text{a long index}}";
    assert!(places_of(tex, "a").iter().all(|letter| letter.left >= -0.1));
}
