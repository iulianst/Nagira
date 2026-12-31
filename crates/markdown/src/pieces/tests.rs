use super::*;

/// The source and kind of each piece, and how many levels it has.
fn pieces(text: &str) -> Vec<(&str, PieceKind, usize)> {
    split(text)
        .pieces
        .iter()
        .map(|piece| (slice(text, piece.range), piece.kind, piece.levels.len()))
        .collect()
}

fn slice(text: &str, range: ByteRange) -> &str {
    &text[range.start as usize..range.end as usize]
}

/// The only piece of `text`.
fn only(text: &str) -> Piece {
    let mut pieces = split(text).pieces;
    assert_eq!(pieces.len(), 1, "{text:?} gives {pieces:?}");
    pieces.remove(0)
}

fn content(text: &str) -> &str {
    slice(text, only(text).content)
}

/// The innermost item around `piece`.
fn item(piece: &Piece) -> Item {
    match piece.levels.last() {
        Some(Level::Item(item)) => *item,
        other => panic!("expected an item, got {other:?}"),
    }
}

/// The width of the outermost item around the only piece of `text`.
fn width(text: &str) -> usize {
    match only(text).levels.first() {
        Some(Level::Item(item)) => item.width,
        other => panic!("expected an item, got {other:?}"),
    }
}

use PieceKind::{Empty, Paragraph, Source};

#[test]
fn a_list_is_cut_at_its_items_at_any_depth() {
    let text = "- a\n  - b\n    1. c\n- d\n";
    assert_eq!(
        pieces(text),
        [
            ("- a\n", Paragraph, 1),
            ("  - b\n", Paragraph, 2),
            ("    1. c\n", Paragraph, 3),
            ("- d\n", Paragraph, 1),
        ]
    );
    assert!(split(text).pieces.iter().all(|piece| item(piece).starts));
}

#[test]
fn each_block_in_an_item_or_a_quote_is_a_piece() {
    let text = "- a\n\n  b\n";
    assert_eq!(
        pieces(text),
        [("- a\n\n", Paragraph, 1), ("  b\n", Paragraph, 1)]
    );
    assert!(!item(&split(text).pieces[1]).starts);
    assert_eq!(
        pieces("> a\n>\n> b\n"),
        [("> a\n>\n", Paragraph, 1), ("> b\n", Paragraph, 1)]
    );
}

#[test]
fn blank_lines_belong_to_the_piece_before_or_to_the_first() {
    assert_eq!(
        pieces("\n\na\n\n\nb\n"),
        [("\n\na\n\n\n", Paragraph, 0), ("b\n", Paragraph, 0)]
    );
}

#[test]
fn empty_items_and_quotes_are_pieces() {
    assert_eq!(
        pieces("- a\n-\n- b\n"),
        [
            ("- a\n", Paragraph, 1),
            ("-\n", Empty, 1),
            ("- b\n", Paragraph, 1)
        ]
    );
    assert_eq!(pieces(">\n"), [(">\n", Empty, 1)]);
}

#[test]
fn an_item_with_only_a_nested_list_has_a_piece() {
    let nested = ("  - b", Paragraph, 2);
    assert_eq!(pieces("- \n  - b"), [("- \n", Empty, 1), nested]);
    assert_eq!(
        pieces("- a\n-\n  - b"),
        [("- a\n", Paragraph, 1), ("-\n", Empty, 1), nested]
    );
    let split = split("- \n  - b");
    assert_eq!(split.pieces[0].content, ByteRange::new(2, 2));
    assert!(item(&split.pieces[0]).starts);
    let Level::Item(outer) = split.pieces[1].levels[0] else {
        panic!("an item is around the nested one");
    };
    assert!(!outer.starts);
    assert_eq!(pieces("- - b"), [("- - b", Paragraph, 2)]);
    assert_eq!(pieces("-\n  > b").len(), 2);
}

#[test]
fn text_without_a_block_is_source() {
    assert_eq!(
        pieces("[a]: x\n[b]: y\n\ntext\n"),
        [("[a]: x\n[b]: y\n\n", Source, 0), ("text\n", Paragraph, 0)]
    );
    assert_eq!(
        pieces("> [a]: x\n>\n> b\n"),
        [("> [a]: x\n>\n", Source, 1), ("> b\n", Paragraph, 1)]
    );
    assert_eq!(pieces("- [a]: x\n"), [("- [a]: x\n", Source, 1)]);
}

#[test]
fn a_marker_alone_on_its_line_belongs_to_the_item() {
    assert_eq!(pieces("-\n  a\n"), [("-\n  a\n", Paragraph, 1)]);
    let text = "1.\n   ```\n   x\n   ```\n";
    let piece = only(text);
    assert!(matches!(piece.kind, PieceKind::Code(Some(_))));
    assert_eq!(slice(text, piece.content), "   x");
    assert_eq!(pieces("- [ ]\n"), [("- [ ]\n", Empty, 1)]);
    // The box can be on the next line.
    assert_eq!(pieces("-\n  [ ] a\n"), [("-\n  [ ] a\n", Paragraph, 1)]);
    assert_eq!(pieces("-\n  [ ]\n"), [("-\n  [ ]\n", Empty, 1)]);
}

#[test]
fn content_keeps_the_spaces_at_the_end() {
    assert_eq!(content("hello \n"), "hello ");
    assert_eq!(content("## a  ##\n"), "a ");
    assert_eq!(content("a \nb \n"), "a \nb ");
}

#[test]
fn content_starts_at_the_backslash_of_an_escape() {
    assert_eq!(content("- \\*a*\n"), "\\*a*");
}

#[test]
fn content_without_text_is_where_typing_starts() {
    for (text, at) in [
        ("# \n", 2),
        ("# #\n", 2),
        ("- \n", 2),
        ("-   \n", 4),
        ("-      \n", 2),
        ("#\n", 1),
        ("-\n", 1),
        ("- [ ] \n", 6),
    ] {
        assert_eq!(only(text).content, ByteRange::new(at, at), "{text:?}");
    }
}

#[test]
fn content_starts_after_a_marker_on_its_line() {
    assert_eq!(content("- <div>\n"), "<div>");
    assert_eq!(content("- [a]: x\n"), "[a]: x");
    assert_eq!(content("-      code\n"), "     code");
}

#[test]
fn an_item_knows_its_width() {
    for (text, expected) in [
        ("   - > a\n      > b\n", 5),
        ("123. > a\n     > b\n", 5),
        ("-\ta\n", 4),
        ("-\n  a\n", 2),
        ("-      code\n", 2),
    ] {
        assert_eq!(width(text), expected, "{text:?}");
    }
}

#[test]
fn numbers_and_boxes_are_as_shown() {
    let split = split("7. a\n7. b\n");
    let numbers: Vec<_> = split
        .pieces
        .iter()
        .map(|piece| item(piece).number)
        .collect();
    assert_eq!(numbers, [Some(7), Some(8)]);
    assert_eq!(item(&only("- [x] a\n")).task, Some(true));
    assert_eq!(content("- [x] a\n"), "a");
}

#[test]
fn front_matter_is_code() {
    let text = "---\na: b\nc: d\n---\n\nx\n";
    let pieces = split(text).pieces;
    let closed = Fence {
        indent: 0,
        closed: true,
    };
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].kind, PieceKind::Code(Some(closed)));
    assert_eq!(slice(text, pieces[0].content), "a: b\nc: d");
    assert_eq!(slice(text, pieces[1].content), "x");
}

#[test]
fn a_fence_is_measured_from_its_container() {
    let fence = |text| match only(text).kind {
        PieceKind::Code(Some(fence)) => (fence.indent, fence.closed),
        other => panic!("expected fenced code, got {other:?}"),
    };
    assert_eq!(fence(">   ```\n>   a\n> ```\n"), (2, true));
    assert_eq!(fence("- ~~~\n  a\n  ```\n"), (0, false));
    assert_eq!(fence("```"), (0, false));
}

#[test]
fn an_open_fence_ends_where_its_code_does() {
    assert_eq!(content("```\na\n\n\n"), "a\n\n\n");
    assert_eq!(content("> - ```\n>   a\n> "), ">   a");
    // A line with more than the fence does not close it.
    assert_eq!(content("```\na\n```>\n"), "a\n```>\n");
}

#[test]
fn open_code_ends_in_an_empty_line() {
    for (text, expected) in [
        ("```\nx\n", "x\n"),
        ("```\r\nx\r\n", "x\r\n"),
        ("```\n", ""),
        ("```\n\n", "\n"),
        ("> ```\n> x\n> ", "> x\n> "),
        ("> ```\n> ", "> "),
        ("- ```\n  x\n  ", "  x\n  "),
        ("<div>\n", "<div>\n"),
        ("> <div>\n> ", "<div>\n> "),
        // Text on these last lines would not be in the block.
        ("> ```\n> x\n", "> x"),
        ("- ```\n  x\n", "  x"),
        ("```\nx\n```\n", "x"),
        ("<div>\n\n", "<div>"),
    ] {
        assert_eq!(content(text), expected, "{text:?}");
    }
    // A line without its marker ends the quote, and the last line is in another one.
    let pieces = split("> ```\n\n> ").pieces;
    assert_eq!(pieces[0].content, ByteRange::new(5, 5));
    let long = format!("```\n{}", "x\n".repeat(64));
    assert_eq!(slice(&long, only(&long).content), &long[4..]);
}

#[test]
fn long_code_is_cut_at_lines() {
    let code = "x\n".repeat(200);
    let text = format!("```\n{code}```\n");
    let pieces = split(&text).pieces;
    let places: Vec<_> = pieces.iter().map(|piece| piece.place).collect();
    assert_eq!(
        places,
        [Place::First, Place::Middle, Place::Middle, Place::Last]
    );
    let contents: Vec<_> = pieces
        .iter()
        .map(|piece| slice(&text, piece.content))
        .collect();
    assert_eq!(contents.join("\n") + "\n", code);
    assert!(slice(&text, pieces[0].range).starts_with("```\nx"));
    assert!(slice(&text, pieces[3].range).ends_with("x\n```\n"));

    let long = format!("```\n{}\n```\n", "x".repeat(1024 * 1024));
    assert_eq!(split(&long).pieces.len(), 1);
}

#[test]
fn code_is_cut_by_size_too() {
    let line = "x".repeat(PIECE_BYTES / 2) + "\n";
    let text = format!("```\n{}```\n", line.repeat(3));
    assert_eq!(split(&text).pieces.len(), 3);
}

#[test]
fn a_math_block_is_one_piece() {
    let count = |text: &str| split(text).pieces.len();
    let block = |info: &str, code: &str| format!("```{info}\n{code}```\n");
    let lines = "x\n".repeat(100);
    assert_eq!(only(&block("math", &lines)).place, Place::Only);
    assert_eq!(count(&block(" math  x", &lines)), 1);
    for info in ["rs", "mathematica", "Math", "", "&#109;athematica"] {
        assert_eq!(count(&block(info, &lines)), 2, "{info:?}");
    }
    // As the parser reads it, which Read mode does too.
    for info in ["&#109;ath", "math&#32;x", "math&nbsp;x", "math \\`&amp;"] {
        let text = block(info, &lines).replace("```", "~~~");
        assert_eq!(count(&text), 1, "{info:?}");
        assert!(only(&text).is_math(&text), "{info:?}");
    }
    let quoted = block("math", &lines).replace('\n', "\n> ");
    assert_eq!(count(&format!("> {}", quoted.trim_end_matches("> "))), 1);
    // Without its end it is code.
    assert_eq!(count(&format!("```math\n{lines}")), 2);

    let line = "x".repeat(127) + "\n";
    let limit = line.repeat(PIECE_BYTES / 128) + "\n";
    assert_eq!(
        only(&block("math", &limit)).content.len() as usize,
        PIECE_BYTES
    );
    assert!(count(&block("math", &(limit + "y\n"))) > 1);
    assert!(count(&block("math", &line.repeat(17 * 8))) > 1);
}

#[test]
fn a_diagram_is_one_piece() {
    let count = |text: &str| split(text).pieces.len();
    let block = |info: &str, code: &str| format!("```{info}\n{code}```\n");
    let lines = "x\n".repeat(100);
    let [middle, long] = [20, 40].map(|kilobytes| "x --> y\n".repeat(kilobytes * 1024 / 8));
    for code in [&lines, &middle, &long] {
        for info in ["mermaid", " Mermaid  x", "MERMAID"] {
            let text = block(info, code);
            let piece = only(&text);
            assert_eq!(piece.place, Place::Only, "{info:?}");
            assert!(piece.is_diagram(&text) && piece.is_drawn(&text), "{info:?}");
            assert!(!piece.is_math(&text), "{info:?}");
        }
        // Without its end it is code.
        assert!(count(&format!("```mermaid\n{code}")) > 1);
        assert!(count(&block("rs", code)) > 1);
        assert!(count(&block("mermaidx", code)) > 1);
        let quoted = block("mermaid", code).replace('\n', "\n> ");
        assert_eq!(count(&format!("> {}", quoted.trim_end_matches("> "))), 1);
    }
    // As the parser reads it, which Read mode does too.
    for info in ["&#109;ermaid", "mermaid&nbsp;x", "Mermaid \\`&amp;"] {
        let text = block(info, &lines).replace("```", "~~~");
        assert!(only(&text).is_diagram(&text), "{info:?}");
    }
    let open = "```mermaid\nx";
    assert!(!only(open).is_drawn(open));
}

#[test]
fn a_paragraph_over_the_limit_is_source() {
    let line = "x".repeat(127) + "\n";
    let limit = line.repeat(PIECE_BYTES / 128);
    let fits = limit.trim_end().to_owned() + "y";
    assert_eq!(fits.len(), PIECE_BYTES);
    assert_eq!(only(&fits).kind, Paragraph);

    let text = format!("- [ ] {fits}z\n");
    let pieces = split(&text).pieces;
    assert!(pieces.len() > 1);
    assert!(pieces.iter().all(|piece| piece.kind == Source));
    assert!(slice(&text, pieces[0].content).starts_with('x'));
}

#[test]
fn a_text_of_blank_lines_has_no_pieces() {
    for text in ["", "\n", " \r\n\t\r\n"] {
        assert_eq!(split(text).pieces, [], "{text:?}");
    }
}

/// The lines of the only piece of `text`, without their prefixes.
fn unprefixed(text: &str) -> Vec<&str> {
    let piece = only(text);
    let mut at = piece.content.start as usize;
    let mut lines = Vec::new();
    while at < piece.content.end as usize {
        let end = line_end(text, at);
        lines.push(text[at + piece.line_prefix(text, at)..end].trim_end());
        at = end;
    }
    lines
}

#[test]
fn a_line_loses_its_markers_and_the_indent_of_code() {
    assert_eq!(unprefixed("> - <div>\n>     x\n"), ["<div>", "  x"]);
    assert_eq!(unprefixed("-      a\n       b\n"), [" a", " b"]);
    assert_eq!(unprefixed(">   ```\n>    a\n> b\n"), [" a", "b"]);
    // The quote takes one column of the tab and the code takes the others.
    assert_eq!(unprefixed(">\t\ta\n"), ["\ta"]);
}

#[test]
fn the_language_is_what_follows_an_opening_fence() {
    let language = |text: &str| -> Vec<Option<String>> {
        let range = |piece: &Piece| piece.language(text);
        let shown = |range: ByteRange| text[range.start as usize..range.end as usize].to_owned();
        let pieces = split(text).pieces;
        pieces.iter().map(|piece| range(piece).map(shown)).collect()
    };
    let some = |text: &str| vec![Some(text.to_owned())];
    assert_eq!(language("```rust\na\n```"), some("rust"));
    assert_eq!(language("```rust"), some("rust"));
    assert_eq!(language("```"), some(""));
    assert_eq!(language("```\r\n"), some(""));
    assert_eq!(language("```\n```"), some(""));
    assert_eq!(language("\n\n~~~~ a b\r\n~~~~"), some(" a b"));
    assert_eq!(language("> - ```c\n>   a"), some("c"));
    assert_eq!(language("> - ```c\n>   ```"), some("c"));
    assert_eq!(language("    ```\n    a"), [None]);
    assert_eq!(language("---\na: b\n---\n"), [None]);
    let long = format!("```c\n{}```", "a\n".repeat(PIECE_LINES + 1));
    assert_eq!(language(&long), [Some("c".to_owned()), None]);
}

#[test]
fn the_language_needs_no_text_after_it() {
    let text = "\n> - ~~~ a`b c\n>   d\n";
    let piece = only(text);
    let name = ByteRange::new(8, 12);
    assert_eq!(slice(text, name), " a`b");
    assert_eq!(piece.language(&text[..12]), Some(name));
    assert_eq!(piece.language(&text[..5]), None);
}
