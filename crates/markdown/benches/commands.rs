//! The commands on all of the 20k-line stress document: `cargo bench -p nagira-markdown --bench commands`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::BlockType::{
    BulletList, Code, Heading, NumberedList, Paragraph, Quote, TaskList,
};
use nagira_markdown::edit::{block_state, set_block};
use nagira_markdown::{Piece, PieceKind, split};

const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

fn commands(c: &mut Criterion) {
    let split = split(STRESS);
    let all = ByteRange::new(0, STRESS.len() as u32);
    let mut middle = split.pieces[split.pieces.len() / 2..].iter();
    let is_plain = |piece: &&Piece| piece.kind == PieceKind::Paragraph && piece.levels.is_empty();
    let middle = middle.find(is_plain).expect("a paragraph").content.start;
    let caret = ByteRange::new(middle, middle);
    let mut group = c.benchmark_group("stress-20k");
    group.sample_size(10);
    let types = [
        Paragraph,
        Heading(1),
        Heading(3),
        BulletList,
        NumberedList,
        TaskList,
        Quote,
        Code,
    ];
    for to in types {
        for (range, name) in [(all, "all"), (caret, "one block")] {
            group.bench_function(format!("{to:?} on {name}"), |b| {
                b.iter(|| set_block(black_box(STRESS), LineEnding::Lf, &split, range, to));
            });
            group.bench_function(format!("state of {to:?} on {name}"), |b| {
                b.iter(|| block_state(black_box(STRESS), &split, range, to));
            });
        }
    }
    group.finish();
}

criterion_group!(benches, commands);
criterion_main!(benches);
