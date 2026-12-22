//! Parsing and cutting the 20k-line stress document: `cargo bench -p nagira-markdown`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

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

criterion_group!(benches, parse, split);
criterion_main!(benches);
