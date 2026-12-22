use std::panic;
use std::time::{Duration, Instant};

use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_parser::parse;
#[cfg(feature = "svg")]
use ratex_svg::{SvgOptions, render_to_svg};

const CORPUS: &str = include_str!("../corpus.txt");
const RUNS: usize = 50;

struct Case {
    group: &'static str,
    source: &'static str,
}

enum Status {
    Ok,
    Failed(String),
    Panicked,
}

struct Run {
    items: usize,
    list: Duration,
    svg: Duration,
}

struct Row {
    group: &'static str,
    source: &'static str,
    status: Status,
    items: usize,
    list_p50: Duration,
    list_p90: Duration,
    svg_p50: Duration,
}

fn corpus() -> Vec<Case> {
    let mut group = "";
    let mut cases = Vec::new();
    for line in CORPUS.lines() {
        if let Some(name) = line.strip_prefix("# ") {
            group = name;
        } else if !line.trim().is_empty() {
            cases.push(Case {
                group,
                source: line,
            });
        }
    }
    cases
}

/// One full pass: parse, layout, validate and build the display list, then the SVG string.
fn run_once(source: &str) -> Result<Run, String> {
    let start = Instant::now();
    let nodes = parse(source).map_err(|e| format!("parse: {e:?}"))?;
    let root = layout(&nodes, &LayoutOptions::default());
    validate_layout(&root).map_err(|e| format!("validate: {e}"))?;
    let list = to_display_list(&root);
    let list_time = start.elapsed();
    #[cfg(feature = "svg")]
    let svg_time = {
        let start = Instant::now();
        std::hint::black_box(render_to_svg(&list, &SvgOptions::default()));
        start.elapsed()
    };
    #[cfg(not(feature = "svg"))]
    let svg_time = Duration::ZERO;
    Ok(Run {
        items: list.items.len(),
        list: list_time,
        svg: svg_time,
    })
}

fn percentile(sorted: &[Duration], pct: usize) -> Duration {
    sorted[(sorted.len() - 1) * pct / 100]
}

fn measure(case: &Case) -> Row {
    let failed = |status| Row {
        group: case.group,
        source: case.source,
        status,
        items: 0,
        list_p50: Duration::ZERO,
        list_p90: Duration::ZERO,
        svg_p50: Duration::ZERO,
    };
    let first = match panic::catch_unwind(|| run_once(case.source)) {
        Ok(Ok(run)) => run,
        Ok(Err(reason)) => return failed(Status::Failed(reason)),
        Err(_) => return failed(Status::Panicked),
    };
    let mut lists = vec![first.list];
    let mut svgs = vec![first.svg];
    for _ in 1..RUNS {
        if let Ok(run) = run_once(case.source) {
            lists.push(run.list);
            svgs.push(run.svg);
        }
    }
    lists.sort();
    svgs.sort();
    Row {
        group: case.group,
        source: case.source,
        status: Status::Ok,
        items: first.items,
        list_p50: percentile(&lists, 50),
        list_p90: percentile(&lists, 90),
        svg_p50: percentile(&svgs, 50),
    }
}

/// Writes `NN.png` for every formula that renders, and prints the index so each file can be matched.
#[cfg(feature = "png")]
pub fn write_pngs(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let options = SvgOptions {
        embed_glyphs: true,
        ..SvgOptions::default()
    };
    for (index, case) in corpus().iter().enumerate() {
        let Ok(nodes) = parse(case.source) else {
            continue;
        };
        let root = layout(&nodes, &LayoutOptions::default());
        if validate_layout(&root).is_err() {
            continue;
        }
        let svg = render_to_svg(&to_display_list(&root), &options);
        let path = dir.join(format!("{index:02}.png"));
        crate::png::render_svg_to_png(&svg, &path)?;
        println!("{index:02}  [{}] {}", case.group, case.source);
    }
    Ok(())
}

fn micros(d: Duration) -> f64 {
    d.as_secs_f64() * 1e6
}

pub fn run() {
    let cases = corpus();
    let cold = Instant::now();
    let _ = run_once(cases[0].source);
    println!(
        "cold first formula: {:.2} ms (includes lazy font metrics)",
        cold.elapsed().as_secs_f64() * 1e3
    );

    let rows: Vec<Row> = cases.iter().map(measure).collect();
    for row in &rows {
        match &row.status {
            Status::Ok => println!(
                "ok      {:>6} items  list p50 {:>8.1} us  p90 {:>8.1} us  svg p50 {:>8.1} us  [{}] {}",
                row.items,
                micros(row.list_p50),
                micros(row.list_p90),
                micros(row.svg_p50),
                row.group,
                row.source
            ),
            Status::Failed(reason) => {
                println!("failed  {reason}  [{}] {}", row.group, row.source);
            }
            Status::Panicked => println!("PANIC   [{}] {}", row.group, row.source),
        }
    }

    let ok: Vec<&Row> = rows
        .iter()
        .filter(|r| matches!(r.status, Status::Ok))
        .collect();
    let panicked = rows
        .iter()
        .filter(|r| matches!(r.status, Status::Panicked))
        .count();
    let worst = ok.iter().max_by_key(|r| r.list_p90).map(|r| r.source);
    println!(
        "summary: {} of {} rendered, {} failed, {} panicked",
        ok.len(),
        rows.len(),
        rows.len() - ok.len() - panicked,
        panicked
    );
    if let Some(source) = worst {
        println!("slowest p90 layout: {source}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The formulas this spike measured as failing. Any other corpus entry must render.
    const MEASURED_FAILURES: [&str; 5] = [
        r"\begin{multline} a + b + c \\ + d \end{multline}",
        r"\mbox{text in mbox}",
        r"\unknowncommand{x}",
        r"\frac{a}{",
        r"{}}}}",
    ];

    #[test]
    fn formulas_render_except_the_measured_failures() {
        for case in corpus() {
            let rendered = run_once(case.source).is_ok();
            let expected_failure = MEASURED_FAILURES.contains(&case.source);
            assert_eq!(
                rendered, !expected_failure,
                "{} [{}]",
                case.source, case.group
            );
        }
    }
}
