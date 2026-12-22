//! Parsing and cutting the 20k-line stress document: `cargo bench -p nagira-markdown`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nagira_core::{ByteRange, Replacement};

const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

fn parse(c: &mut Criterion) {
    c.bench_function("parse stress-20k", |b| {
        b.iter(|| nagira_markdown::parse(black_box(STRESS)));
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

criterion_group!(benches, parse, split, type_a_letter);
criterion_main!(benches);
