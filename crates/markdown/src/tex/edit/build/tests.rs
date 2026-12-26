use std::time::{Duration, Instant};

use nagira_core::ByteRange;

use super::{Script, fraction, insert, script};
use crate::tex::BoxName::{
    All, Brackets, Denominator, Group, Index, Numerator, Power, Root, RootIndex, Text,
};
use crate::tex::edit::tests::{at_caret, shown};
use crate::tex::{BoxName, Tex, TexEdited};

/// What is built at the caret.
#[derive(Clone, Copy, Debug)]
enum Build {
    Fraction,
    Power,
    Index,
    Put(&'static str),
}

use Build::{Fraction, Put};

/// The templates of the buttons, but for those that are one sign.
const TEMPLATES: [&str; 17] = [
    r"\frac{¦}{¦}",
    r"^{¦}",
    r"_{¦}",
    r"\sqrt{¦}",
    r"\sqrt[¦]{¦}",
    r"\sum_{¦}^{¦}",
    r"\prod_{¦}^{¦}",
    r"\int_{¦}^{¦}",
    r"\lim_{¦}",
    r"\left(¦\right)",
    r"\left[¦\right]",
    r"\left\{¦\right\}",
    r"\left|¦\right|",
    r"\hat{¦}",
    r"\bar{¦}",
    r"\vec{¦}",
    r"\text{¦}",
];

const GRIDS: [&str; 3] = [
    r"\begin{pmatrix}¦ & ¦\\ ¦ & ¦\end{pmatrix}",
    r"\begin{cases}¦ & ¦\\ ¦ & ¦\end{cases}",
    r"\begin{aligned}¦ & ¦\\ ¦ & ¦\end{aligned}",
];

/// Builds at the `¦` of `marked`. What is between two of them is selected.
#[track_caller]
fn built(marked: &str, within: BoxName, build: Build) -> Option<(String, BoxName)> {
    let start = marked.find('¦').expect("a caret");
    let without = marked.replacen('¦', "", 1);
    let end = without.find('¦');
    let marked = if end.is_some() { &without } else { marked };
    let (tex, read, place) = at_caret(marked, within);
    let selected = end.map(|end| ByteRange::new(start as u32, end as u32));
    let edited = match build {
        Fraction => fraction(&tex, &read, place),
        Build::Power => script(&tex, &read, place, Script::Power),
        Build::Index => script(&tex, &read, place, Script::Index),
        Put(template) => insert(&tex, &read, place, selected, template),
    }?;
    Some(shown(&tex, &edited))
}

#[track_caller]
fn check(rows: &[(&str, BoxName, Build, &str, BoxName)]) {
    for &(before, within, build, after, then_within) in rows {
        let after = Some((after.to_owned(), then_within));
        assert_eq!(built(before, within, build), after, "{before} {build:?}");
    }
}

/// `/` behind each of these.
#[track_caller]
fn check_fractions(rows: &[(&str, &str)]) {
    for &(before, after) in rows {
        let is_empty = after.contains(r"\frac{¦}");
        let within = if is_empty { Numerator } else { Denominator };
        check(&[(&format!("{before}¦"), All, Fraction, after, within)]);
    }
}

#[test]
fn a_fraction_of_what_is_before_the_caret() {
    check_fractions(&[
        ("x=-b", r"x=-\frac{b}{¦}"),
        ("(a+b)", r"\frac{(a+b)}{¦}"),
        (r"2\pi r", r"\frac{2\pi r}{¦}"),
        ("a+", r"a+\frac{¦}{}"),
        ("x^2", r"\frac{x^2}{¦}"),
        ("", r"\frac{¦}{}"),
        ("a + b", r"a + \frac{b}{¦}"),
        ("a + % c\n b", "a + % c\n \\frac{b}{¦}"),
        (r"a\le\sin x", r"a\le\frac{\sin x}{¦}"),
        (r"1+\sqrt{a+b}", r"1+\frac{\sqrt{a+b}}{¦}"),
        ("a,b", r"a,\frac{b}{¦}"),
        (r"a\quad b", r"a\quad \frac{b}{¦}"),
        (r"a+\,b\,c", r"a+\,\frac{b\,c}{¦}"),
        (r"\alpha", r"\frac{\alpha}{¦}"),
        ("n!", r"\frac{n!}{¦}"),
        ("5€", r"\frac{5€}{¦}"),
        ("25℃", r"\frac{25℃}{¦}"),
        ("a⩲b", r"a⩲\frac{b}{¦}"),
        // An operator with what belongs to it ends it too.
        (r"\int_0^1 x", r"\int_0^1 \frac{x}{¦}"),
        (r"\lim_{x\to0}", r"\lim_{x\to0}\frac{¦}{}"),
        (r"\sum\limits_i i", r"\sum\limits_i \frac{i}{¦}"),
        (r"\sin\limits_i i", r"\sin\limits_i \frac{i}{¦}"),
        (r"\operatorname*{m}_i i", r"\operatorname*{m}_i \frac{i}{¦}"),
        (r"\operatorname{m} i", r"\frac{\operatorname{m} i}{¦}"),
        (r"a\overset{!}{=}b", r"a\overset{!}{=}\frac{b}{¦}"),
        (r"\underset{k}{\sum}b", r"\underset{k}{\sum}\frac{b}{¦}"),
        (r"a\bm{+}b", r"a\bm{+}\frac{b}{¦}"),
        (r"\bm{a+b}c", r"\frac{\bm{a+b}c}{¦}"),
        (r"a\overset{!}{:=}b", r"a\overset{!}{:=}\frac{b}{¦}"),
        (r"a\overset{?}{\not=}b", r"a\overset{?}{\not=}\frac{b}{¦}"),
        (r"a\overset{!}{=\,}b", r"a\overset{!}{=\,}\frac{b}{¦}"),
        (r"a\bm{\sum_i}b", r"a\bm{\sum_i}\frac{b}{¦}"),
        (r"a=\bm{-b}", r"a=\frac{\bm{-b}}{¦}"),
        (r"a=\bm{}b", r"a=\frac{\bm{}b}{¦}"),
        (r"\bm{a}\limits_i i", r"\bm{a}\limits_i \frac{i}{¦}"),
        (r"\overset{!}{a}b", r"\frac{\overset{!}{a}b}{¦}"),
    ]);
}

#[test]
fn brackets_that_are_closed_are_one_sign() {
    check_fractions(&[
        ("1+(a+b)", r"1+\frac{(a+b)}{¦}"),
        ("1+(a+b)^2", r"1+\frac{(a+b)^2}{¦}"),
        ("1+f(a,b)", r"1+\frac{f(a,b)}{¦}"),
        ("1+(a+(b-c)d)", r"1+\frac{(a+(b-c)d)}{¦}"),
        ("1+[a,b)", r"1+\frac{[a,b)}{¦}"),
        (r"\{a+b\}", r"\frac{\{a+b\}}{¦}"),
        (r"1+\bigl(a+b\bigr)", r"1+\frac{\bigl(a+b\bigr)}{¦}"),
        (r"1+\left(a+b\right)", r"1+\frac{\left(a+b\right)}{¦}"),
        ("(a+b", r"(a+\frac{b}{¦}"),
        ("(ab", r"(\frac{ab}{¦}"),
        ("a+b)", r"a+\frac{b)}{¦}"),
        ("1+|a+b|", r"1+\frac{|a+b|}{¦}"),
        ("|a+b|-|c+d|", r"|a+b|-\frac{|c+d|}{¦}"),
        ("P(A|B)", r"\frac{P(A|B)}{¦}"),
        ("P(A|B", r"P(A|\frac{B}{¦}"),
    ]);
}

#[test]
fn lines_in_each_other() {
    check_fractions(&[
        ("1+||a+b||", r"1+\frac{||a+b||}{¦}"),
        ("1+‖a+b‖", r"1+\frac{‖a+b‖}{¦}"),
        ("2||-a+b||", r"\frac{2||-a+b||}{¦}"),
        ("1+| |a+b| - c |", r"1+\frac{| |a+b| - c |}{¦}"),
        (r"1+\bigl||a+b|-c\bigr|", r"1+\frac{\bigl||a+b|-c\bigr|}{¦}"),
        ("1+|a+|b+c|-d|", r"1+\frac{|a+|b+c|-d|}{¦}"),
        ("1+|a+|b||", r"1+\frac{|a+|b||}{¦}"),
        ("1+|a+|(b+c)d||", r"1+\frac{|a+|(b+c)d||}{¦}"),
        // Beside each other.
        ("1+|a||b+c|", r"1+\frac{|a||b+c|}{¦}"),
        ("1+|a^2|_1|b+c|", r"1+\frac{|a^2|_1|b+c|}{¦}"),
        // The first line has no other one.
        ("a|_0^1-|b+c|", r"a|_0^1-\frac{|b+c|}{¦}"),
        ("a||b", r"a||\frac{b}{¦}"),
        // Behind an operator, two of them open too.
        ("|||a||-||b|||", r"\frac{|||a||-||b|||}{¦}"),
        ("1+|a+||b|||", r"1+\frac{|a+||b|||}{¦}"),
        (r"a+|\cdot|", r"a+|\cdot|\frac{¦}{}"),
        // So does one behind the limits of an operator.
        (r"1+|\sum_i|a_i||", r"1+\frac{|\sum_i|a_i||}{¦}"),
        (
            r"1+|a+\int\limits_0^1|b||",
            r"1+\frac{|a+\int\limits_0^1|b||}{¦}",
        ),
        ("a|_0^1|b|", r"a|_0^1\frac{|b|}{¦}"),
        // One that says where something is taken opens nothing.
        ("a|_U=b|_U", r"a|_U=b|_U\frac{¦}{}"),
        (
            r"a\Big|_0^1-b\Big|_0^1c",
            r"a\Big|_0^1-b\Big|_0^1\frac{c}{¦}",
        ),
        ("1+2|a|^2", r"1+\frac{2|a|^2}{¦}"),
        ("1+|_2F_1|", r"1+\frac{|_2F_1|}{¦}"),
    ]);
}

#[test]
fn lines_with_angles() {
    check_fractions(&[
        (r"1+|a\rangle", r"1+\frac{|a\rangle}{¦}"),
        ("a|0⟩+b|1⟩", r"a|0⟩+\frac{b|1⟩}{¦}"),
        (r"(|0\rangle+|1\rangle)", r"\frac{(|0\rangle+|1\rangle)}{¦}"),
        (
            r"1+|a\rangle\langle b|c\rangle",
            r"1+\frac{|a\rangle\langle b|c\rangle}{¦}",
        ),
        (
            r"1+(\langle a|+\langle b|)",
            r"1+\frac{(\langle a|+\langle b|)}{¦}",
        ),
        ("1+(⟨a|_1+⟨b|_1)", r"1+\frac{(⟨a|_1+⟨b|_1)}{¦}"),
        ("1+(⟨a|_1⟨b|_2+c)^2", r"1+\frac{(⟨a|_1⟨b|_2+c)^2}{¦}"),
        ("1+⟨a|_1|b⟩_1", r"1+\frac{⟨a|_1|b⟩_1}{¦}"),
        ("1+⟨f|_U-g|_U⟩", r"1+\frac{⟨f|_U-g|_U⟩}{¦}"),
        (
            r"1+|\langle a|b\rangle|^2",
            r"1+\frac{|\langle a|b\rangle|^2}{¦}",
        ),
        (
            r"1+\langle a|b|c\rangle",
            r"1+\frac{\langle a|b|c\rangle}{¦}",
        ),
        (r"1+(\langle a\rvert+b)", r"1+\frac{(\langle a\rvert+b)}{¦}"),
        (
            r"1+[\langle a,b\rangle)",
            r"1+\frac{[\langle a,b\rangle)}{¦}",
        ),
    ]);
}

#[test]
fn brackets_whose_command_says_the_side() {
    check_fractions(&[
        (r"1+\bigl|a|b|\bigr|", r"1+\frac{\bigl|a|b|\bigr|}{¦}"),
        (r"1+F\bigr|_0^1", r"1+\frac{F\bigr|_0^1}{¦}"),
        (r"1+\bigl]0,1\bigr[", r"1+\frac{\bigl]0,1\bigr[}{¦}"),
        (r"1+\Bigl<a,b\Bigr>^2", r"1+\frac{\Bigl<a,b\Bigr>^2}{¦}"),
        (
            r"1+\bigl\{a\bigm|b\bigr\}",
            r"1+\frac{\bigl\{a\bigm|b\bigr\}}{¦}",
        ),
        (r"a\bigm|b", r"a\bigm|\frac{b}{¦}"),
        (r"1+\bm{(}a+b\bm{)}^2", r"1+\frac{\bm{(}a+b\bm{)}^2}{¦}"),
        (r"1+\bm|a+b\bm|", r"1+\frac{\bm|a+b\bm|}{¦}"),
        (
            r"1+(\bigl|0\bigr\rangle+c)",
            r"1+\frac{(\bigl|0\bigr\rangle+c)}{¦}",
        ),
        (
            r"1+\mathopen{(}a+b\mathclose{)}",
            r"1+\frac{\mathopen{(}a+b\mathclose{)}}{¦}",
        ),
    ]);
}

#[test]
fn signs_of_other_keyboards() {
    check_fractions(&[
        ("1+（a+b）", r"1+\frac{（a+b）}{¦}"),
        ("1+｜a+b｜", r"1+\frac{｜a+b｜}{¦}"),
        ("1+【a+b】", r"1+\frac{【a+b】}{¦}"),
        ("1+〔a+《b+c》〕", r"1+\frac{〔a+《b+c》〕}{¦}"),
        ("1+「a+『b+c』」", r"1+\frac{「a+『b+c』」}{¦}"),
        ("1+〖a+｢b+c｣〗", r"1+\frac{〖a+｢b+c｣〗}{¦}"),
        (
            "1+〚a+〘b+｟c+｛d｝｠〙〛",
            r"1+\frac{〚a+〘b+｟c+｛d｝｠〙〛}{¦}",
        ),
        ("1+|a〉", r"1+\frac{|a〉}{¦}"),
        ("a+〈b", r"a+〈\frac{b}{¦}"),
        ("a＝b", r"a＝\frac{b}{¦}"),
        ("a＞b", r"a＞\frac{b}{¦}"),
        ("a！b", r"\frac{a！b}{¦}"),
        ("a，b", r"a，\frac{b}{¦}"),
        ("a–b", r"a–\frac{b}{¦}"),
        ("a―b", r"a―\frac{b}{¦}"),
        ("a～b", r"a～\frac{b}{¦}"),
        ("a〜b", r"a〜\frac{b}{¦}"),
    ]);
}

/// The shortest of three times that a fraction behind `count` lines and as many of `closing` takes.
fn time(closing: &str, count: usize) -> Duration {
    let tex = "|".repeat(count) + &closing.repeat(count);
    let read = Tex::read(&tex).expect("it is read");
    let place = read.places().last().expect("a place");
    let once = || {
        let start = Instant::now();
        std::hint::black_box(fraction(&tex, &read, place));
        start.elapsed()
    };
    once().min(once()).min(once())
}

#[test]
fn the_time_grows_with_the_length_and_not_its_square() {
    for closing in [")", r"\rangle "] {
        let (few, many) = (time(closing, 3_000), time(closing, 30_000));
        assert!(many < few * 50, "{closing:?}: {few:?}, {many:?}");
    }
}

#[test]
fn what_belongs_together_goes_into_the_fraction() {
    check(&[
        // The caret is before the power, and that is of the `x`.
        ("x¦^2", All, Fraction, r"\frac{x^2}{¦}", Denominator),
        ("x¦ '_1+", All, Fraction, r"\frac{x '_1}{¦}+", Denominator),
        // The limits stay with the sum.
        (
            r"\sum¦_i^n",
            All,
            Fraction,
            r"\sum_i^n\frac{¦}{}",
            Numerator,
        ),
        ("¦^2", All, Fraction, r"\frac{¦}{}^2", Numerator),
        ("^2a¦", All, Fraction, r"^2\frac{a}{¦}", Denominator),
        // This power is of the line.
        (
            r"\left(a\middle|¦^2\right)",
            Brackets,
            Fraction,
            r"\left(a\middle|^2\frac{¦}{}\right)",
            Numerator,
        ),
        (
            r"1+\not x¦",
            All,
            Fraction,
            r"1+\frac{\not x}{¦}",
            Denominator,
        ),
        (r"a\not¦=b", All, Fraction, r"a\not=\frac{¦}{}b", Numerator),
        (
            r"a\not¦2b",
            All,
            Fraction,
            r"a\frac{\not2}{¦}b",
            Denominator,
        ),
        // A switch is for all behind it.
        (
            r"\displaystyle a¦+b",
            All,
            Fraction,
            r"\displaystyle \frac{a}{¦}+b",
            Denominator,
        ),
        (
            r"(\displaystyle a)¦+b",
            All,
            Fraction,
            r"(\displaystyle a)\frac{¦}{}+b",
            Numerator,
        ),
        (
            r"\color{red}{x}¦+b",
            All,
            Fraction,
            r"\color{red}{x}\frac{¦}{}+b",
            Numerator,
        ),
    ]);
    // The power is behind the box, and of the last sign in it.
    for tex in [r"\mod{a¦}^2", r"\mod{a+¦}'"] {
        assert_eq!(built(tex, Group, Fraction), None, "{tex}");
        assert_eq!(built(tex, Group, Put(r"\sqrt{¦}")), None, "{tex}");
    }
}

#[test]
fn a_power_or_an_index() {
    check(&[
        ("x¦", All, Build::Power, "x^{¦}", Power),
        ("x^2¦", All, Build::Power, "x^2¦", Power),
        ("x^{2+a}¦", All, Build::Power, "x^{2+a¦}", Power),
        ("x¦^{2}", All, Build::Power, "x^{2¦}", Power),
        ("x_1¦", All, Build::Power, "x_1^{¦}", Power),
        ("x¦_1", All, Build::Power, "x_1^{¦}", Power),
        ("¦", All, Build::Power, "^{¦}", Power),
        ("¦a", All, Build::Index, "_{¦}a", Index),
        ("¦^2", All, Build::Index, "^2_{¦}", Index),
        ("a¦b", All, Build::Index, "a_{¦}b", Index),
        (r"\alpha¦ b", All, Build::Power, r"\alpha^{¦} b", Power),
        ("x^2¦", All, Build::Index, "x^2_{¦}", Index),
        ("x^2¦", Power, Build::Index, "x^{2_{¦}}", Index),
        // A power goes right behind a `'`, and an index behind all.
        ("x'¦", All, Build::Power, "x'^{¦}", Power),
        ("x'_1¦", All, Build::Power, "x'^{¦}_1", Power),
        ("x' _1¦", All, Build::Power, "x'^{¦} _1", Power),
        ("x_1'¦", All, Build::Power, "x_1'^{¦}", Power),
        ("x'^2¦", All, Build::Index, "x'^2_{¦}", Index),
        (r"\not¦=", All, Build::Power, r"\not=^{¦}", Power),
        ("(a+b)¦", All, Build::Power, "(a+b)^{¦}", Power),
    ]);
    assert_eq!(built(r"\mod{a¦}^2", Group, Build::Index), None);
}

#[test]
fn in_a_box_without_braces() {
    check(&[
        ("x^2¦", Power, Fraction, r"x^{\frac{2}{¦}}", Denominator),
        ("x^¦2", Power, Fraction, r"x^{\frac{¦}{}2}", Numerator),
        (r"\sqrt x¦", Root, Build::Power, r"\sqrt {x^{¦}}", Power),
        ("x^¦2¦", Power, Put(r"\sqrt{¦}"), r"x^{\sqrt{2¦}}", Root),
    ]);
}

#[test]
fn in_a_text_they_are_signs() {
    check(&[
        (r"\text{a¦}", Text, Fraction, r"\text{a/¦}", Text),
        (
            r"\text{a¦}",
            Text,
            Build::Power,
            r"\text{a\textasciicircum¦}",
            Text,
        ),
        (r"\text{a¦}", Text, Build::Index, r"\text{a\_¦}", Text),
    ]);
    assert_eq!(built(r"\text{a¦}", Text, Put(r"\sqrt{¦}")), None);
}

/// `template` at `marked`, whose caret is in the box that has all.
#[track_caller]
fn put(marked: &str, template: &'static str) -> String {
    let Some((after, _)) = built(marked, All, Put(template)) else {
        panic!("{template} is not put at {marked}");
    };
    after
}

#[test]
fn each_template_is_put_in() {
    for template in TEMPLATES {
        let (first, rest) = template.split_once('¦').expect("a box");
        let rest = rest.replace('¦', "");
        assert_eq!(put("a¦b", template), format!("a{first}¦{rest}b"));
        assert_eq!(put(r"\alpha¦", template), format!(r"\alpha{first}¦{rest}"));
        // What is selected goes into the first box, and the caret into the next one.
        let (first, rest) = template.split_once('¦').expect("a box");
        let rest = match rest.split_once('¦') {
            Some((before, behind)) => format!("{before}¦{behind}"),
            None => format!("¦{rest}"),
        };
        assert_eq!(put("a¦bc¦d", template), format!("a{first}bc{rest}d"));
    }
    for template in GRIDS {
        let grid = template.replace('¦', "");
        assert_eq!(put("a¦b", template), format!("a{grid}¦b"));
        assert_eq!(put(r"\alpha¦", template), format!(r"\alpha{grid}¦"));
        let filled = template.replacen('¦', "bc", 1).replace('¦', "");
        assert_eq!(put("a¦bc¦d", template), format!("a{filled}¦d"));
    }
}

#[test]
fn a_template_without_a_box() {
    assert_eq!(put("a¦b", r"\alpha"), r"a\alpha¦ b");
    assert_eq!(put("a¦2", r"\alpha"), r"a\alpha¦2");
    assert_eq!(put(r"\alpha¦", r"\pm"), r"\alpha\pm¦");
    assert_eq!(put("a¦b^2¦c", r"\alpha"), r"a\alpha¦ c");
    assert_eq!(put("a¦b^2¦c", ""), "a¦c");
    // As a sign that is typed, it gets the power.
    assert_eq!(put("a¦b¦^2", r"\alpha"), r"a\alpha¦^2");
}

#[test]
fn what_is_selected_comes_with_what_belongs_to_it() {
    for (before, after) in [
        ("¦a+b¦", r"\frac{a+b}{¦}"),
        ("a¦ +¦ b", r"a \frac{+}{¦} b"),
        ("¦x¦^2+", r"\frac{x^2}{¦}+"),
        ("+x¦^2¦+", r"+\frac{x^2}{¦}+"),
        (r"\sum¦_i i¦", r"\frac{\sum_i i}{¦}"),
        (r"a\not¦=¦b", r"a\frac{\not=}{¦}b"),
        (r"a¦\not¦=b", r"a\frac{\not=}{¦}b"),
        (r"\not¦\not=¦", r"\frac{\not\not=}{¦}"),
        // The switch stays, since it is for the `+c` too.
        (r"¦\displaystyle a¦+c", r"\displaystyle \frac{a}{¦}+c"),
        (r"¦a\displaystyle b¦", r"\frac{a\displaystyle b}{¦}"),
    ] {
        assert_eq!(put(before, r"\frac{¦}{¦}"), after, "{before}");
    }
    // Else the `+c` would lose the switch or the color.
    for tex in [r"¦a\displaystyle b¦+c", r"¦\color{red}{x}¦+c"] {
        assert_eq!(built(tex, All, Put(r"\frac{¦}{¦}")), None, "{tex}");
    }
    let marked = r"\left(¦\displaystyle a¦\middle|b\right)";
    let with_switch = built(marked, Brackets, Put(r"\frac{¦}{¦}"));
    let after = r"\left(\displaystyle \frac{a}{¦}\middle|b\right)";
    assert_eq!(with_switch, Some((after.to_owned(), Denominator)));
    // Not only whole parts.
    let (tex, read, place) = at_caret(r"a¦\frac{x}{y}", All);
    let range = ByteRange::new(place.at, place.at + 7);
    assert_eq!(insert(&tex, &read, place, Some(range), r"\hat{¦}"), None);
}

#[test]
fn a_script_that_is_put_in_goes_to_the_other_one() {
    check(&[
        ("x_1¦n¦+", All, Put("^{¦}"), "x_1^{n¦}+", Power),
        ("x^2¦i¦", All, Put("_{¦}"), "x^2_{i¦}", Index),
        ("x'¦n¦", All, Put("^{¦}"), "x'^{n¦}", Power),
        ("x_1¦ % c\nn¦", All, Put("^{¦}"), "x_1 % c\n^{n¦}", Power),
        ("x_1¦", All, Put("^{¦}"), "x_1^{¦}", Power),
        ("x¦^2", All, Put("_{¦}"), "x^2_{¦}", Index),
        (r"\sum^n¦i¦", All, Put("_{¦}"), r"\sum^n_{i¦}", Index),
    ]);
    // A second power, and one that has to be before the index. In braces they would be of nothing.
    assert_eq!(built("x^2¦n¦", All, Put("^{¦}")), None);
    assert_eq!(built("x'_1¦n¦", All, Put("^{¦}")), None);
}

#[test]
fn braces_where_a_template_would_read_otherwise() {
    check(&[
        // A second power.
        ("¦^2", All, Put(r"\sum_{¦}^{¦}"), r"{\sum_{¦}^{}}^2", Index),
        // The `]` would end the index.
        ("¦a]b¦", All, Put(r"\sqrt[¦]{¦}"), r"\sqrt[{a]b}]{¦}", Root),
        (
            "¦{a}_{b}¦",
            All,
            Put(r"\sqrt[¦]{¦}"),
            r"\sqrt[{{a}_{b}}]{¦}",
            Root,
        ),
        (
            r"\left(¦a¦\right)",
            Brackets,
            Put(r"\hat{¦}"),
            r"\left(\hat{a¦}\right)",
            Group,
        ),
        (
            r"\sqrt[¦]{x}",
            RootIndex,
            Fraction,
            r"\sqrt[\frac{¦}{}]{x}",
            Numerator,
        ),
    ]);
}

#[test]
fn a_place_that_is_none() {
    let (tex, read, place) = at_caret("ab¦", All);
    let elsewhere = crate::tex::Place { at: 9, ..place };
    let builds: [Option<TexEdited>; 3] = [
        fraction(&tex, &read, elsewhere),
        script(&tex, &read, elsewhere, Script::Power),
        insert(&tex, &read, elsewhere, None, "x"),
    ];
    assert_eq!(builds, [None, None, None]);
    // A template that cannot be read.
    assert_eq!(insert(&tex, &read, place, None, r"\frac{¦}"), None);
    assert!(Tex::read(&tex).is_some());
}
