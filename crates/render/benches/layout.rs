//! Building the display items of the 20k-line stress document: `cargo bench -p nagira-render`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

fn items(c: &mut Criterion) {
    let blocks = nagira_markdown::parse(STRESS);
    c.bench_function("display items stress-20k", |b| {
        b.iter(|| nagira_render::items(black_box(&blocks)));
    });
}

criterion_group!(benches, items);
criterion_main!(benches);
