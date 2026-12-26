//! Changes in the code of a fenced block, with the whole document after each.

use nagira_core::newline::dominant;
use nagira_core::{ByteRange, Replacement};

use super::{CodeChange, Fenced};
use crate::edit::{Edited, Spot};
use crate::{Block, PieceKind, parse, split};

/// A change in the code: what is before it, what goes and what comes.
type Change<'a> = (&'a str, &'a str, &'a str);

/// The first block of code of `text`.
fn with_code<T>(text: &str, read: impl FnOnce(Option<Fenced<'_>>) -> T) -> T {
    let split = split(text);
    let is_code = |kind: PieceKind| matches!(kind, PieceKind::Code(_));
    let mut pieces = split.pieces.iter();
    let piece = pieces.position(|piece| is_code(piece.kind));
    read(Fenced::new(Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece: piece.expect("a block of code"),
    }))
}

fn in_code(code: &str, (before, old, new): Change<'_>) -> CodeChange {
    let found = code.find(&[before, old].concat()).expect("the code");
    let start = (found + before.len()) as u32;
    CodeChange {
        range: ByteRange::new(start, start + old.len() as u32),
        text: new.to_owned(),
    }
}

/// Makes `changes` in the code of `text`, with the caret behind the last of them, and checks where that is.
fn write(text: &str, changes: &[Change<'_>]) -> Option<Edited> {
    let (edited, wanted, caret) = with_code(text, |fenced| {
        let fenced = fenced.expect("a closed block");
        let changes: Vec<_> = changes
            .iter()
            .map(|&change| in_code(fenced.code(), change))
            .collect();
        let (mut wanted, mut from) = (String::new(), 0);
        for change in &changes {
            wanted.push_str(&fenced.code()[from..change.range.start as usize]);
            wanted.push_str(&change.text);
            from = change.range.end as usize;
        }
        let caret = wanted.len() as u32;
        wanted.push_str(&fenced.code()[from..]);
        Some((fenced.write(&changes, caret)?, wanted, caret))
    })?;
    let after = edited.made.apply(text).expect("a text");
    with_code(&after, |fenced| {
        let fenced = fenced.expect("a closed block");
        assert_eq!(fenced.code(), wanted, "{text:?}");
        assert_eq!(edited.caret, fenced.place(caret), "{text:?}");
    });
    Some(edited)
}

#[track_caller]
fn check(before: &str, changes: &[Change<'_>], after: &str) {
    let made = write(before, changes).expect("an edit").made;
    assert_eq!(made.apply(before).as_deref(), Some(after), "{before:?}");
}

#[test]
fn a_change_keeps_the_block_around_it() {
    let arrow = ("A --> B", "", "\nB --> C");
    for (before, change, after) in [
        (
            "> ```mermaid\n> graph TD\n> A --> B\n> ```\n",
            arrow,
            "> ```mermaid\n> graph TD\n> A --> B\n> B --> C\n> ```\n",
        ),
        (
            "- ```mermaid\r\n  graph TD\r\n  A --> B\r\n  ```\r\n",
            arrow,
            "- ```mermaid\r\n  graph TD\r\n  A --> B\r\n  B --> C\r\n  ```\r\n",
        ),
        // The first space after a `>` belongs to it.
        (
            ">```mermaid\n>graph TD\n>   A --> B\n>```\n",
            ("A --> B", "", "\n  B --> C"),
            ">```mermaid\n>graph TD\n>   A --> B\n>   B --> C\n>```\n",
        ),
        // Whole lines go with their own start and their own line break.
        (
            "> ```mermaid\n>graph TD\n> A\n> B\n> ```\n",
            ("", "A\n", ""),
            "> ```mermaid\n>graph TD\n> B\n> ```\n",
        ),
        (
            "> ```mermaid\n> graph TD\r\n> A\n> ```\n",
            ("graph TD", "\nA", ""),
            "> ```mermaid\n> graph TD\r\n> ```\n",
        ),
        (
            "> ```mermaid\n> graph TD\n> A\n>B\n> ```\n",
            ("A", "\n", " --> "),
            "> ```mermaid\n> graph TD\n> A --> B\n> ```\n",
        ),
        (
            "```mermaid\n```\n",
            ("", "", "flowchart TD\n    A[New]"),
            "```mermaid\nflowchart TD\n    A[New]\n```\n",
        ),
        (
            "> - ~~~mermaid\n>   ~~~",
            ("", "", "graph TD\n  A"),
            "> - ~~~mermaid\n>   graph TD\n>     A\n>   ~~~",
        ),
        // The first line of a block is as far in as the next.
        (
            "  ```\n  ```\n",
            ("", "", "a\nb"),
            "  ```\n  a\n  b\n  ```\n",
        ),
        (
            ">  ```\n>  ```\n",
            ("", "", "\n\na"),
            ">  ```\n>\n>\n>  a\n>  ```\n",
        ),
    ] {
        check(before, &[change], after);
    }
    check(
        "~~~mermaid\ngraph TD\nA --> B\n~~~",
        &[("graph ", "TD", "LR"), ("--> ", "B", "C")],
        "~~~mermaid\ngraph LR\nA --> C\n~~~",
    );
}

#[test]
fn a_line_that_closes_the_block_is_not_written() {
    for (before, change) in [
        ("```mermaid\nA\n```\n", ("", "A", "```")),
        ("```mermaid\nA\n```\n", ("A", "", "\n   `````  \nB")),
        ("> - ~~~~\n>   A``\n>   ~~~~\n", ("", "A``", "~~~~")),
        // The two parts of a fence that are joined, and one that loses its indent.
        ("```\n`\n``\n```\n", ("`", "\n", "")),
        ("```\n    ```\n```\n", ("", "  ", "")),
    ] {
        assert_eq!(write(before, &[change]), None, "{before:?}");
    }
    check("```\nA\n```\n", &[("", "A", "``")], "```\n``\n```\n");
    check("```\nA\n```\n", &[("", "A", "~~~")], "```\n~~~\n```\n");
    check("```\nA\n```\n", &[("", "A", "``` b")], "```\n``` b\n```\n");
}

/// Makes `change` in the last block of code of `text`: front matter counts as code too.
fn with_code_below(text: &str, change: Change<'_>) -> Option<String> {
    let split = split(text);
    let fenced = Fenced::new(Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece: split.pieces.len() - 1,
    })?;
    let edited = fenced.write(&[in_code(fenced.code(), change)], 0)?;
    edited.made.apply(text)
}

#[test]
fn a_line_that_ends_front_matter_is_not_written() {
    let title = ("", "", "---\ntitle: T\n---\n");
    for (before, change) in [
        ("---\nt: x\n\n```mermaid\nA\n```\n", title),
        ("+++\na = 1\n\n```\nb\n```\n", ("", "b", "+++")),
        ("---\nt: x\n\n```\n--\n-\n```\n", ("--", "\n", "")),
    ] {
        assert_eq!(write(before, &[change]), None, "{before:?}");
    }
    // Here it ends nothing: a mark is before it, no key is above it, or there is front matter already.
    for (before, after) in [
        (
            "---\nt: x\n\n> ```\n> A\n> ```\n",
            "---\nt: x\n\n> ```\n> ---\n> title: T\n> ---\n> A\n> ```\n",
        ),
        (
            "---\n\n```\nA\n```\n",
            "---\n\n```\n---\ntitle: T\n---\nA\n```\n",
        ),
        (
            "---\nt: x\n---\n\n```\nA\n```\n",
            "---\nt: x\n---\n\n```\n---\ntitle: T\n---\nA\n```\n",
        ),
    ] {
        let made = with_code_below(before, title);
        assert_eq!(made.as_deref(), Some(after), "{before:?}");
    }
}

#[test]
fn one_replacement_for_two_changes() {
    let text = "> ```mermaid\n> graph TD\n> A --> B\n> ```\n";
    let changes = [("graph ", "TD", "LR"), ("--> ", "B", "C")];
    let made = write(text, &changes).expect("an edit").made;
    let start = text.find("TD").expect("a start") as u32;
    let end = text.find("B\n").expect("an end") as u32 + 1;
    let wanted = Replacement {
        range: ByteRange::new(start, end),
        text: "LR\n> A --> C".to_owned(),
    };
    assert_eq!(made, wanted);
}

#[test]
fn what_is_between_two_changes_stays() {
    for (before, changes, after) in [
        // Each line has a start and a line break of its own.
        (
            "> ```\n>a\r\n>  b\n> c\r\n>\td\n> ```\n",
            &[("", "a", "x"), ("", "d", "y")][..],
            "> ```\n>x\r\n>  b\n> c\r\n>\ty\n> ```\n",
        ),
        // On one line.
        (
            ">```\n>\ta b c\n>```\n",
            &[("", "a", "x"), ("b ", "c", "y")],
            ">```\n>\tx b y\n>```\n",
        ),
        // A line that goes, or comes, right above one with a change.
        (
            ">```\n>a\r\n>\tb c\n>```\n",
            &[("", "a\n", ""), ("b ", "c", "y")],
            ">```\n>\tb y\n>```\n",
        ),
        (
            ">```\n>\tb c\n>```\n",
            &[("", "", "x\n"), ("b ", "c", "y")],
            ">```\n>x\n>\tb y\n>```\n",
        ),
        (
            ">```\n> a\n>\tb c\n>```\n",
            &[("a\n", "", "x\n"), ("b ", "c", "y")],
            ">```\n> a\n>x\n>\tb y\n>```\n",
        ),
        // A line in place of another keeps the line break, and the tab below it.
        (
            ">```\n>a\r\n>\tb\n>```\n",
            &[("", "a\n", "x\n"), ("", "b", "y")],
            ">```\n>x\r\n>\ty\n>```\n",
        ),
        // Lines that go behind one with a change.
        (
            "> ```\n> a b\r\n>c\n>d\n> ```\n",
            &[("", "a", "x"), ("b", "\nc", "")],
            "> ```\n> x b\r\n>d\n> ```\n",
        ),
        // Two that touch are one: a line in place of another.
        (
            "> ```\n> a\r\n>b\n>c\r\n> ```\n",
            &[("a", "\nb", ""), ("b", "", "\nx")],
            "> ```\n> a\r\n>x\n>c\r\n> ```\n",
        ),
    ] {
        check(before, changes, after);
    }
}

#[test]
fn what_stays_is_not_written() {
    let text = "> ```\n> a\r\n>b\n> ```\n";
    // Only the letter differs, so the line break above it is as it was.
    let made = write(text, &[("a", "\nb", "\nc")]).expect("an edit").made;
    let start = text.find('b').expect("a letter") as u32;
    let wanted = Replacement {
        range: ByteRange::new(start, start + 1),
        text: "c".to_owned(),
    };
    assert_eq!(made, wanted);
    for changes in [&[][..], &[("", "a", "a")]] {
        let made = write(text, changes).expect("an edit").made;
        assert!(made.range.is_empty() && made.text.is_empty(), "{made:?}");
    }
}

#[test]
fn a_tab_that_is_partly_indent() {
    let text = ">```\n>\ta\n>```\n";
    // Its two columns in the code are no byte.
    let change = |start, end, new: &str| CodeChange {
        range: ByteRange::new(start, end),
        text: new.to_owned(),
    };
    let write = |change: CodeChange| {
        with_code(text, |fenced| {
            let fenced = fenced.expect("a closed block");
            assert_eq!(fenced.code(), "  a");
            let made = fenced.write(&[change], 0).map(|edited| edited.made);
            made.map(|made| made.apply(text).expect("a text"))
        })
    };
    let after = |line: &str| Some(format!(">```\n{line}\n>```\n"));
    assert_eq!(write(change(0, 1, "")), after(">  a"));
    assert_eq!(write(change(1, 2, "")), after(">  a"));
    assert_eq!(write(change(1, 1, "b")), after(">  b a"));
    assert_eq!(write(change(0, 0, "b")), after(">b  a"));
    assert_eq!(write(change(0, 2, "")), after(">a"));
    assert_eq!(write(change(2, 3, "b")), after(">\tb"));
    assert_eq!(write(change(0, 0, "b\n")), after(">b\n>\ta"));
}

#[test]
fn changes_that_do_not_fit() {
    let text = "```\né b\n```\n";
    with_code(text, |fenced| {
        let fenced = fenced.expect("a closed block");
        let write = |ranges: &[(u32, u32)]| {
            let change = |&(start, end): &(u32, u32)| CodeChange {
                range: ByteRange::new(start, end),
                text: "x".to_owned(),
            };
            let changes: Vec<_> = ranges.iter().map(change).collect();
            fenced.write(&changes, 0)
        };
        assert!(write(&[(0, 2), (3, 4)]).is_some());
        for ranges in [
            &[(0, 1)][..],
            &[(4, 5)],
            &[(9, 9)],
            &[(3, 4), (0, 2)],
            &[(0, 3), (2, 4)],
        ] {
            assert_eq!(write(ranges), None, "{ranges:?}");
        }
        assert_eq!(fenced.place(99), fenced.place(4));
        assert_eq!((fenced.at(0), fenced.at(99)), (0, 4));
    });
}

#[test]
fn only_a_closed_block_of_one_piece() {
    let long = "x\n".repeat(crate::PIECE_LINES + 1);
    for text in [
        "---\na: b\n---\n",
        "```\na\n",
        "    a\n",
        &["```\n", &long, "```\n"].concat(),
    ] {
        with_code(text, |fenced| assert!(fenced.is_none(), "{text:?}"));
    }
}

#[test]
fn the_code_of_usual_charts() {
    let text = include_str!("../../../../../tests/fixtures/markdown/flowcharts.md");
    let split = split(text);
    let codes = (0..split.pieces.len()).filter_map(|piece| {
        let ending = dominant(text);
        let split = &split;
        let fenced = Fenced::new(Spot {
            text,
            ending,
            split,
            piece,
        });
        fenced.map(|fenced| fenced.code().to_owned() + "\n")
    });
    let blocks = parse(text).into_iter();
    let read = blocks.filter_map(|block| match block {
        Block::CodeBlock { text, .. } => Some(text.into_owned()),
        _ => None,
    });
    let codes: Vec<_> = codes.collect();
    assert_eq!(codes.len(), 43);
    assert_eq!(codes, read.collect::<Vec<_>>());
}
