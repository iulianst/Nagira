use super::{LIMITS, chart};
use crate::flowchart::{Limits, Unread, read};

/// A chart with this many boxes, arrows and subgraphs, in lists of 20.
fn items(count: usize) -> String {
    let mut code = String::from("graph TD\nsubgraph s\nA\nend\n");
    let list = |names: std::ops::Range<usize>| {
        let names: Vec<_> = names.map(|name| format!("n{name}")).collect();
        names.join(" & ")
    };
    // Two items above, and 19 boxes and 18 arrows more in each line.
    let lines = (count - 2) / 37;
    for line in 0..lines {
        let start = line * 19;
        code.extend([format!("n{start} --> {}\n", list(start + 1..start + 19))]);
    }
    let start = lines * 19;
    let rest = (count - 2) % 37;
    if rest > 0 {
        code.extend([list(start..start + rest), "\n".to_owned()]);
    }
    code
}

#[test]
fn the_reader_stops_at_its_limits() {
    let count = |code: &str| {
        let chart = chart(code);
        chart.boxes().len() + chart.arrows().len() + chart.subgraphs().len()
    };
    assert_eq!(count(&items(399)), 399);
    assert_eq!(count(&items(400)), 400);
    assert_eq!(read(&items(401), &LIMITS), Err(Unread::TooLarge));
    // 20 boxes on each side are 400 arrows, which are counted before they are made.
    let list = |name: &str| {
        (0..20)
            .map(|n| format!("{name}{n}"))
            .collect::<Vec<_>>()
            .join("&")
    };
    let code = format!("graph TD\n{} --> {}", list("a"), list("b"));
    assert_eq!(read(&code, &LIMITS), Err(Unread::TooLarge));

    let deep = |depth: usize| format!("graph TD\n{}A", "subgraph\n".repeat(depth));
    assert_eq!(chart(&deep(8)).subgraphs().len(), 8);
    assert_eq!(read(&deep(9), &LIMITS), Err(Unread::TooLarge));

    let line = |len: usize| format!("graph TD\n%%{}\nA", "x".repeat(len - 2));
    assert_eq!(chart(&line(1_000)).boxes().len(), 1);
    assert_eq!(read(&line(1_001), &LIMITS), Err(Unread::TooLarge));

    let code = |bytes: usize| {
        let lines = format!("{}\n", "a&".repeat(400) + "a").repeat(bytes / 802);
        let code = format!("graph TD\n{lines}");
        let rest = bytes - code.len();
        code + &"\n".repeat(rest)
    };
    assert_eq!(chart(&code(32 * 1024)).boxes().len(), 1);
    assert_eq!(read(&code(32 * 1024 + 1), &LIMITS), Err(Unread::TooLarge));
}

/// Without a limit for a line, these lists would be 67 million arrows.
#[test]
fn a_huge_list_is_refused() {
    let code = format!(
        "graph TD\n{}a --> {}b",
        "a&".repeat(8_180),
        "b&".repeat(8_190)
    );
    assert_eq!(read(&code, &LIMITS), Err(Unread::TooLarge));
    let without = Limits {
        line: code.len(),
        ..LIMITS
    };
    assert_eq!(read(&code, &without), Err(Unread::TooLarge));
}
