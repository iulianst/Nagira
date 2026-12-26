//! Parsing, cutting and formatting the 20k-line stress document: `cargo bench -p nagira-markdown`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{Format, format_state, set_format};
use nagira_markdown::flowchart::{self, Limits};

const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

fn parse(c: &mut Criterion) {
    c.bench_function("parse stress-20k", |b| {
        b.iter(|| nagira_markdown::parse(black_box(STRESS)));
    });
}

fn parse_with_math(c: &mut Criterion) {
    c.bench_function("parse stress-20k with math", |b| {
        b.iter(|| nagira_markdown::parse_with_math(black_box(STRESS)));
    });
    let formulas = "The sum $a_1 + b$ is *less* than $x^2$ here.\n\n".repeat(10_000);
    c.bench_function("parse 10,000 paragraphs with formulas", |b| {
        b.iter(|| nagira_markdown::parse(black_box(&formulas)));
    });
    c.bench_function("parse 10,000 paragraphs with formulas with math", |b| {
        b.iter(|| nagira_markdown::parse_with_math(black_box(&formulas)));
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

/// A flowchart with this many boxes, about half as many arrows more, and a text on each fifth of them.
fn chart(boxes: usize) -> String {
    let named = (1..=boxes).map(|number| format!("  n{number}[Step number {number}]\n"));
    let tree = (2..=boxes).map(|number| {
        let text = if number % 5 == 0 { "|yes|" } else { "" };
        format!("  n{} -->{text} n{number}\n", number / 2)
    });
    let across = (1..boxes.saturating_sub(4)).step_by(2);
    let across = across.map(|number| format!("  n{number} --> n{}\n", number + 4));
    let lines: String = named.chain(tree).chain(across).collect();
    format!("flowchart TD\n{lines}")
}

fn read_flowcharts(c: &mut Criterion) {
    let limits = Limits {
        bytes: 32 * 1024,
        line: 1_000,
        items: 400,
        depth: 8,
    };
    for boxes in [5, 25, 150] {
        let code = chart(boxes);
        c.bench_function(&format!("read a flowchart with {boxes} boxes"), |b| {
            b.iter(|| flowchart::read(black_box(&code), &limits).expect("it reads"));
        });
    }
    let list = "a&".repeat(limits.bytes / 2);
    c.bench_function("refuse a flowchart with 32 KB of a&a&…", |b| {
        b.iter(|| flowchart::read(black_box(&list), &limits).expect_err("a line is too long"));
    });
}

criterion_group!(
    benches,
    parse,
    parse_with_math,
    split,
    type_a_letter,
    read_flowcharts,
    format_everything
);
criterion_main!(benches);
