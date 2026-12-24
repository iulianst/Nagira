//! The commands on all of the 20k-line stress document, and in long lists: `cargo bench -p nagira-markdown --bench
//! commands`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::BlockType::{
    BulletList, Code, Heading, NumberedList, Paragraph, Quote, TaskList,
};
use nagira_markdown::edit::{
    block_state, can_continue, can_restart, continue_numbers, restart_numbers, set_block,
};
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

/// The numbering commands in one list of 20k items: in the last one of a list that is right, and in one that starts
/// with another number and comes after a list.
fn numbers(c: &mut Criterion) {
    let list = |first: usize| -> String {
        let items = first..first + 20_000;
        items.fold(String::new(), |text, number| {
            text + &number.to_string() + ". a\n"
        })
    };
    let mut group = c.benchmark_group("list-20k");
    group.sample_size(10);
    for (text, name) in [
        (list(1), "right"),
        (["1. a\n\nb\n\n", &list(7)].concat(), "to number"),
    ] {
        let split = split(&text);
        let caret = text.len() as u32 - 1;
        let at = ByteRange::new(caret, caret);
        group.bench_function(format!("restart, {name}"), |b| {
            b.iter(|| restart_numbers(black_box(&text), LineEnding::Lf, &split, caret, at));
        });
        group.bench_function(format!("continue, {name}"), |b| {
            b.iter(|| continue_numbers(black_box(&text), LineEnding::Lf, &split, caret, at));
        });
        group.bench_function(format!("can restart, {name}"), |b| {
            b.iter(|| can_restart(black_box(&text), &split, caret));
        });
        group.bench_function(format!("can continue, {name}"), |b| {
            b.iter(|| can_continue(black_box(&text), &split, caret));
        });
    }
    group.finish();
}

/// Items that all run together when their markers go, so that each needs a blank line.
fn tight(c: &mut Criterion) {
    let mut group = c.benchmark_group("tight-list");
    group.sample_size(10);
    for count in [2_000, 20_000] {
        let text = "- word b\n".repeat(count);
        let split = split(&text);
        let all = ByteRange::new(0, text.len() as u32);
        group.bench_function(format!("Paragraph on {count}"), |b| {
            b.iter(|| set_block(black_box(&text), LineEnding::Lf, &split, all, Paragraph));
        });
    }
    group.finish();
}

criterion_group!(benches, commands, numbers, tight);
criterion_main!(benches);
