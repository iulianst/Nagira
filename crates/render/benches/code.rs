//! Reading the 16 KB of a code block that get colors: `cargo bench -p nagira-render --bench code`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nagira_render::{COLORED_BYTES, Code, Language};

const USUAL: (&str, &str) = ("rust", "fn main() { let x = \"a\"; } // c\n");

/// What the engine takes longest for, repeated, by language. The tests have the same list.
const SLOW: [(&str, &str); 9] = [
    ("scss", r"{#\#"),
    ("less", "{\"\"@@"),
    ("css", r"{<'::\'''"),
    ("svelte", "<?php> "),
    ("wolfram", "_a"),
    ("abap", "-a"),
    ("astro", "<?php-->"),
    ("html", "<?php%>(*"),
    ("mdx", "\\``` "),
];

fn read(c: &mut Criterion, name: &str, (info, piece): (&str, &str)) {
    let language = Language::of_info(info).expect("a known language");
    let shown = piece.repeat(COLORED_BYTES / piece.len());
    c.bench_function(name, |b| {
        b.iter(|| Code::of_text(language, black_box(&shown)).map(|code| code.spans()));
    });
}

fn usual(c: &mut Criterion) {
    read(c, "usual code 16 KB", USUAL);
}

fn slow(c: &mut Criterion) {
    for case in SLOW {
        read(c, &format!("slow {} 16 KB", case.0), case);
    }
}

criterion_group!(benches, usual, slow);
criterion_main!(benches);
