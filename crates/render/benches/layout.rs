//! Building the display items and the fields of the 20k-line stress document: `cargo bench -p nagira-render`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

fn items(c: &mut Criterion) {
    let blocks = nagira_markdown::parse(STRESS);
    c.bench_function("display items stress-20k", |b| {
        b.iter(|| nagira_render::items(black_box(&blocks)));
    });
}

fn fields(c: &mut Criterion) {
    let split = nagira_markdown::split(STRESS);
    c.bench_function("100 fields stress-20k", |b| {
        b.iter(|| {
            for piece in &split.pieces[..100] {
                black_box(nagira_render::field(STRESS, piece, &split.definitions));
            }
        });
    });
}

criterion_group!(benches, items, fields);
criterion_main!(benches);
