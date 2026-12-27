//! Parsing, cutting and formatting the 20k-line stress document, and reading TeX: `cargo bench -p nagira-markdown`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{Format, format_state, set_format};
use nagira_markdown::tex::{Tex, type_sign};

const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

fn parse(c: &mut Criterion) {
    c.bench_function("parse stress-20k", |b| {
        b.iter(|| nagira_markdown::parse(black_box(STRESS)));
    });
}

fn parse_for_reading(c: &mut Criterion) {
    c.bench_function("parse stress-20k for reading", |b| {
        b.iter(|| nagira_markdown::parse_for_reading(black_box(STRESS)));
    });
    let formulas = "The sum $a_1 + b$ is *less* than $x^2$ here.\n\n".repeat(10_000);
    c.bench_function("parse 10,000 paragraphs with formulas", |b| {
        b.iter(|| nagira_markdown::parse(black_box(&formulas)));
    });
    c.bench_function("parse 10,000 paragraphs with formulas for reading", |b| {
        b.iter(|| nagira_markdown::parse_for_reading(black_box(&formulas)));
    });
}

fn parse_addresses(c: &mut Criterion) {
    let addresses = "See https://a.b/c_d and www.e.f, or write to *g@h.i*.\n\n".repeat(20_000);
    c.bench_function("parse 20,000 paragraphs with addresses", |b| {
        b.iter(|| nagira_markdown::parse_for_reading(black_box(&addresses)));
    });
}

fn split(c: &mut Criterion) {
    c.bench_function("split stress-20k", |b| {
        b.iter(|| nagira_markdown::split(black_box(STRESS)));
    });
}

/// A letter typed in the middle, and taken away again.
fn type_a_letter(c: &mut Criterion) {
    let half = STRESS.len() / 2;
    let at = half + STRESS[half..].find("\n\n").expect("a paragraph ends") - 1;
    let typed = [&STRESS[..at], "x", &STRESS[at..]].concat();
    let at = at as u32;
    let put_in = Replacement {
        range: ByteRange::new(at, at),
        text: "x".to_owned(),
    };
    let taken_out = Replacement {
        range: ByteRange::new(at, at + 1),
        text: String::new(),
    };
    let mut split = nagira_markdown::split(STRESS);
    c.bench_function("type and delete a letter in stress-20k", |b| {
        b.iter(|| {
            split.update(black_box(&typed), &put_in);
            split.update(black_box(STRESS), &taken_out);
        });
    });
}

/// The commands of the toolbar with everything selected.
fn format_everything(c: &mut Criterion) {
    let split = nagira_markdown::split(STRESS);
    let everything = ByteRange::new(0, STRESS.len() as u32);
    for format in [
        Format::Strong,
        Format::Emphasis,
        Format::Strikethrough,
        Format::Code,
    ] {
        c.bench_function(&format!("give stress-20k the format {format:?}"), |b| {
            b.iter(|| set_format(black_box(STRESS), &split, everything, format));
        });
        let given = set_format(STRESS, &split, everything, format).expect("it changes");
        let text = given.edited.made.apply(STRESS).expect("the range fits");
        let split = nagira_markdown::split(&text);
        c.bench_function(&format!("state of {format:?} in all of stress-20k"), |b| {
            b.iter(|| format_state(black_box(&text), &split, given.range, format));
        });
        c.bench_function(&format!("take {format:?} off all of stress-20k"), |b| {
            b.iter(|| set_format(black_box(&text), &split, given.range, format));
        });
    }
}

/// The longest formula that is drawn, 16 KiB, made of those that the engine is tested with.
fn longest_tex() -> String {
    let formulas = include_str!("../../ui/src/math/corpus.txt").lines();
    let formulas: Vec<_> = formulas.filter(|tex| Tex::read(tex).is_some()).collect();
    let mut tex = String::new();
    for formula in formulas.into_iter().cycle() {
        if tex.len() + formula.len() >= 16 * 1024 {
            break;
        }
        tex.push_str(formula);
        tex.push('\n');
    }
    tex
}

/// Each key in an open formula reads it anew, once or a few times, so that has to stay under a millisecond.
fn read_tex(c: &mut Criterion) {
    let tex = longest_tex();
    assert!(Tex::read(&tex).is_some(), "the formulas are read together");
    c.bench_function("read 16 KiB of TeX", |b| {
        b.iter(|| Tex::read(black_box(&tex)));
    });
}

/// A sign typed behind the first one, and one in a power, which gets braces.
fn type_in_tex(c: &mut Criterion) {
    let tex = longest_tex();
    let read = Tex::read(&tex).expect("the formulas are read together");
    let mut places = read.places().skip(1);
    for name in ["behind a sign", "in a power"] {
        let place = places.next().expect("the first formula has a power");
        c.bench_function(&format!("type {name} in 16 KiB of TeX"), |b| {
            b.iter(|| type_sign(black_box(&tex), &read, place, 'y').expect("it can be typed"));
        });
    }
}

criterion_group!(
    benches,
    parse,
    parse_for_reading,
    parse_addresses,
    split,
    type_a_letter,
    format_everything,
    read_tex,
    type_in_tex
);
criterion_main!(benches);
