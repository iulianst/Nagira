//! What goes into the numerator when a `/` is typed.

use std::time::{Duration, Instant};

use super::Build::Fraction;
use super::check;
use crate::tex::BoxName::{All, Denominator, Numerator};
use crate::tex::Tex;
use crate::tex::edit::build::fraction;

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
        // The line of the `⟨a|` is not one that the next line closes.
        ("1+⟨a|_1+f|_0^1", r"1+⟨a|_1+f|_0^1\frac{¦}{}"),
        ("1+⟨a|+f|_0^1", r"1+⟨a|+f|_0^1\frac{¦}{}"),
        ("1+⟨a|_1+|b|", r"1+⟨a|_1+\frac{|b|}{¦}"),
        ("1+⟨|⟨a|b⟩|,c⟩", r"1+\frac{⟨|⟨a|b⟩|,c⟩}{¦}"),
        ("1+⟨|⟨a|b⟩|", r"1+⟨\frac{|⟨a|b⟩|}{¦}"),
        ("1+⟨|a|_1,b⟩", r"1+\frac{⟨|a|_1,b⟩}{¦}"),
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

/// Such as `\hat{=}`, which is still a comparison.
#[test]
fn a_sign_that_only_looks_otherwise_is_what_it_was() {
    check_fractions(&[
        (r"a\hat{=}b", r"a\hat{=}\frac{b}{¦}"),
        (r"a\dot{\cup}b", r"a\dot{\cup}\frac{b}{¦}"),
        (r"a\mathrm{=}b", r"a\mathrm{=}\frac{b}{¦}"),
        (r"a\cancel{=}b", r"a\cancel{=}\frac{b}{¦}"),
        (r"\overline{\lim}_n a", r"\overline{\lim}_n \frac{a}{¦}"),
        (
            r"1+\cancel{(}a+b\cancel{)}",
            r"1+\frac{\cancel{(}a+b\cancel{)}}{¦}",
        ),
        (
            r"\hat{a}\mathbf{b+c}\dot{}d",
            r"\frac{\hat{a}\mathbf{b+c}\dot{}d}{¦}",
        ),
        (r"a\mathord{+}b", r"\frac{a\mathord{+}b}{¦}"),
        (r"a\textcolor{red}{=}b", r"a\textcolor{red}{=}\frac{b}{¦}"),
        (
            r"a\textcolor[HTML]{ff0000} {\hat{=}}b",
            r"a\textcolor[HTML]{ff0000} {\hat{=}}\frac{b}{¦}",
        ),
        (
            r"1+\textcolor{red}{(}a+b\textcolor{red}{)}^2",
            r"1+\frac{\textcolor{red}{(}a+b\textcolor{red}{)}^2}{¦}",
        ),
        (r"1+a\textcolor{red}{b}", r"1+\frac{a\textcolor{red}{b}}{¦}"),
        // With one within another it is not looked at, and counts as a letter.
        (
            r"1+a\textcolor{red}{b\textcolor{blue}{c}}",
            r"1+\frac{a\textcolor{red}{b\textcolor{blue}{c}}}{¦}",
        ),
    ]);
}

/// Of the signs that the engine does not know, only those that are surely no operators go into the fraction.
#[test]
fn signs_that_the_engine_does_not_know() {
    for sign in "､・･。‐‑‒•➕➖✕➔﹢﹦⏐￫🡒،؛⸱\u{387}".chars() {
        let after = format!(r"a{sign}\frac{{b}}{{¦}}");
        check_fractions(&[(&format!("a{sign}b"), &after)]);
    }
    for sign in "я語ーｱ¢￥€℃㎡％‰′´’‼⌀☉🍎½①𝑥𝟙𝛁𝜕\u{2206}".chars()
    {
        let after = format!(r"1+\frac{{a{sign}}}{{¦}}");
        check_fractions(&[(&format!("1+a{sign}"), &after)]);
    }
    // A sign with marks of its own.
    check_fractions(&[
        ("1+क्त", r"1+\frac{क्त}{¦}"),
        ("1+☀️", r"1+\frac{☀️}{¦}"),
        ("1+👩\u{200d}🔬", "1+\\frac{👩\u{200d}🔬}{¦}"),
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
