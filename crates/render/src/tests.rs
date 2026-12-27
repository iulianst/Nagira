use std::sync::Arc;

use super::*;
use nagira_markdown::parse;

/// The row items of a document, asserting it holds no tables.
fn row_items(markdown: &str) -> Vec<Row> {
    items(&parse(markdown))
        .into_iter()
        .map(|item| match item {
            Item::Row(row) => row,
            Item::Table(table) => panic!("expected rows, got a table: {table:?}"),
        })
        .collect()
}

#[test]
fn headings_map_to_heading_rows_with_their_level() {
    let rows = row_items("# Title\n\n### Third\n");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].role, Role::Heading(1));
    assert_eq!(rows[0].text, "Title");
    assert_eq!(rows[1].role, Role::Heading(3));
    assert_eq!(rows[1].text, "Third");
}

#[test]
fn paragraph_inlines_become_text_and_spans() {
    let rows = row_items("**strong** and *em* and `code`\n");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].role, Role::Paragraph);
    assert_eq!(rows[0].text, "strong and em and code");
    let strong = rows[0]
        .spans
        .iter()
        .find(|s| s.style == Style::Strong)
        .expect("strong span");
    assert_eq!(
        &rows[0].text[strong.range.start as usize..strong.range.end as usize],
        "strong"
    );
    assert!(rows[0].spans.iter().any(|s| s.style == Style::Emphasis));
    assert!(rows[0].spans.iter().any(|s| s.style == Style::Code));
}

#[test]
fn bullet_lists_get_a_marker_on_the_first_row_of_each_item() {
    let rows = row_items("- one\n- two\n");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].text, "• one");
    assert_eq!(rows[1].text, "• two");
    assert_eq!(rows[0].depth, 1);
}

#[test]
fn ordered_lists_number_from_their_start() {
    let rows = row_items("3. three\n4. four\n");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].text, "3. three");
    assert_eq!(rows[1].text, "4. four");
}

#[test]
fn nested_lists_indent_and_keep_their_own_markers() {
    let rows = row_items("- outer\n  - inner\n");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].text, "• outer");
    assert_eq!(rows[0].depth, 1);
    assert_eq!(rows[1].text, "• inner");
    assert_eq!(rows[1].depth, 2);
}

#[test]
fn quotes_indent_their_content() {
    let rows = row_items("> quoted\n");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].role, Role::Paragraph);
    assert_eq!(rows[0].depth, 1);
    assert_eq!(rows[0].text, "quoted");
}

#[test]
fn code_blocks_keep_their_text_and_role() {
    let rows = row_items("```rs\nfn main() {}\n```\n");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].role, Role::CodeBlock);
    assert_eq!(rows[0].text, "fn main() {}");
}

#[test]
fn a_row_has_the_tag_as_it_is_written() {
    // The tag of the only row with one.
    let tag = |markdown: &str| {
        let mut tags = row_items(markdown).into_iter().filter_map(|row| row.tag);
        let tag = tags.next();
        assert_eq!(tags.next(), None, "{markdown:?}");
        tag
    };
    let long = "a".repeat(64);
    for (info, expected) in [
        ("rs", "rs"),
        (r"c\+\+", "c"),
        ("&amp;", ""),
        ("", ""),
        ("  ", ""),
        ("  js x ", "js"),
        ("title=\"a\"", ""),
        ("mermaid", "mermaid"),
        (&long, &long),
        (&format!("{long}a"), &format!("{long}…")),
    ] {
        for markdown in [
            format!("~~~{info}\na\n~~~\n"),
            format!("```{info}"),
            format!("a\n\n> ```{info}\n> a\n> ```"),
            format!("1. a\n\n   -   ````{info}\n       a\n"),
        ] {
            for markdown in [markdown.replace('\n', "\r\n"), markdown] {
                assert_eq!(tag(&markdown).as_deref(), Some(expected), "{markdown:?}");
            }
        }
    }
    for markdown in [
        "    a",
        "    ```rs",
        "<div>",
        "<!-- ``` -->",
        "---\na: 1\n---\n",
        "+++\na = 1\n+++\n",
        "a `b`",
        "$$\na\n$$",
    ] {
        assert_eq!(tag(markdown), None, "{markdown:?}");
    }
}

#[test]
fn a_closed_mermaid_fence_is_a_diagram() {
    let code = "graph LR\nA-->B";
    for (markdown, depth) in [
        (format!("```mermaid\n{code}\n```\n"), 0),
        (format!("```Mermaid\n{code}\n```\n"), 0),
        (format!("``` MERMAID title=x\n{code}\n```\n"), 0),
        (format!("~~~mermaid\n{code}\n~~~\n"), 0),
        ("> ```mermaid\n> graph LR\n> A-->B\n> ```\n".to_owned(), 1),
    ] {
        let rows = row_items(&markdown);
        assert_eq!(rows.len(), 1, "{markdown:?}");
        assert_eq!(rows[0].role, Role::Diagram, "{markdown:?}");
        assert_eq!(rows[0].text, code, "{markdown:?}");
        assert_eq!(rows[0].depth, depth, "{markdown:?}");
    }
    for markdown in [
        "```mmd\nA\n```\n",
        "```mermaidx\nA\n```\n",
        "```{mermaid}\nA\n```\n",
        "```\nA\n```\n",
        "```mermaid\nA\n",
        "    ```mermaid\n    A\n    ```\n",
    ] {
        let rows = row_items(markdown);
        assert_eq!(rows.len(), 1, "{markdown:?}");
        assert_eq!(rows[0].role, Role::CodeBlock, "{markdown:?}");
    }
}

#[test]
fn a_diagram_in_a_list_has_its_marker_in_a_row_of_its_own() {
    // As long as each other, so that the ranges are the same too.
    let diagram = row_items("- ```mermaid\n  A\n  ```\n- b\n");
    let mut code = row_items("- ```rs     \n  A\n  ```\n- b\n");
    assert_eq!(diagram[1].role, Role::Diagram);
    assert_eq!(code[1].role, Role::CodeBlock);
    code[1].role = Role::Diagram;
    code[1].language = Language::of_info("mermaid");
    code[1].tag = Some("mermaid".to_owned());
    assert_eq!(diagram, code);
}

#[test]
fn a_marker_before_code_a_table_or_a_rule_has_its_own_row() {
    for markdown in [
        "- ```\n  cargo build\n  ```\n",
        "- | a |\n  | --- |\n  | 1 |\n",
        "- ***\n",
    ] {
        let items = items(&parse(markdown));
        assert_eq!(items.len(), 2, "{markdown:?}");
        assert!(
            matches!(&items[0], Item::Row(row) if row.text == "•"),
            "{markdown:?}: {:?}",
            items[0]
        );
        assert!(
            !matches!(&items[1], Item::Row(row) if row.text.contains('•')),
            "{markdown:?}"
        );
    }
}

#[test]
fn thematic_breaks_become_empty_rows() {
    let rows = row_items("a\n\n---\n\nb\n");
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].role, Role::ThematicBreak);
    assert_eq!(rows[1].text, "");
}

#[test]
fn tables_become_structured_items_with_column_alignment() {
    let text = "| Name | Score | Note |\n| :--- | :---: | ---: |\n| alpha | 1 | **good** |\n| beta | 2 |\n";
    let items = items(&parse(text));
    assert_eq!(items.len(), 1);
    let Item::Table(table) = &items[0] else {
        panic!("expected a table item");
    };
    assert_eq!(
        table.alignments,
        [ColumnAlign::Left, ColumnAlign::Center, ColumnAlign::Right]
    );
    assert_eq!(table.head.len(), 3);
    assert_eq!(table.head[0].text, "Name");
    assert_eq!(table.head[2].text, "Note");
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0][2].text, "good");
    // A short body row is padded to the table's column count.
    assert_eq!(table.rows[1].len(), 3);
    assert_eq!(table.rows[1][2].text, "");
    // Cell spans key into the cell's own text.
    let strong = table.rows[0][2]
        .spans
        .iter()
        .find(|s| s.style == Style::Strong)
        .expect("strong span");
    assert_eq!(
        &table.rows[0][2].text[strong.range.start as usize..strong.range.end as usize],
        "good"
    );
    // The table's source range keys the whole table in the source text.
    let keyed = &text[table.source.start as usize..table.source.end as usize];
    assert!(keyed.contains("| Name | Score | Note |"), "{keyed:?}");
    assert!(keyed.contains("| beta | 2 |"), "{keyed:?}");
}

#[test]
fn table_alignment_markers_map_to_column_alignments() {
    let text = "| a | b | c | d |\n| --- | :--- | :---: | ---: |\n| 1 | 2 | 3 | 4 |\n";
    let items = items(&parse(text));
    let Item::Table(table) = &items[0] else {
        panic!("expected a table item");
    };
    assert_eq!(
        table.alignments,
        [
            ColumnAlign::Left,
            ColumnAlign::Left,
            ColumnAlign::Center,
            ColumnAlign::Right
        ]
    );
}

#[test]
fn tables_keep_their_nesting_depth() {
    let items = items(&parse("> | a |\n> | --- |\n> | 1 |\n"));
    let Item::Table(table) = &items[0] else {
        panic!("expected a table item");
    };
    assert_eq!(table.depth, 1);
}

#[test]
fn images_become_placeholders_with_their_alt_text() {
    let rows = row_items("![the alt](x.png)\n");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text, "[image: the alt]");
}

#[test]
fn spans_key_offsets_into_the_row_text_after_marker_prefixing() {
    // A strong span inside a list item: the marker shifts the offsets.
    let rows = row_items("- **bold**\n");
    assert_eq!(rows[0].text, "• bold");
    let span = rows[0]
        .spans
        .iter()
        .find(|s| s.style == Style::Strong)
        .expect("strong span");
    assert_eq!(
        &rows[0].text[span.range.start as usize..span.range.end as usize],
        "bold"
    );
}

#[test]
fn a_task_draws_a_box_that_shows_whether_it_is_checked() {
    let text = "- [ ] a\n- [x] **b**\n\n1. [x] c\n";
    let items = items(&parse(text));
    let rows: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            Item::Row(row) => Some(row.text.as_str()),
            Item::Table(_) => None,
        })
        .collect();
    assert_eq!(rows, ["\u{2610} a", "\u{2611} b", "1. \u{2611} c"]);
    let Item::Row(checked) = &items[1] else {
        panic!("a row");
    };
    let bold = checked.spans[0].range;
    assert_eq!(&checked.text[bold.start as usize..bold.end as usize], "b");
}

#[test]
fn a_table_is_the_same_as_in_the_whole_document() {
    for text in [
        "a\n\n| [b] | c |\n|---|:-:|\n| **d** | [e](u) |\n\n[b]: x",
        "> - | [b][C d] |\n>   |---|\n>   | e |\n\n[c D]: x",
        "- a\n\n      - | b |\n        |---|\r\n        | e |",
        "| a |\n|---|",
        "[r]: u\n2. a | [b][r]\n-|-\nc | d\n",
        "> [r]: u\n> <b>\n> |-|\n> | c |\n",
        // Rows, since each has four spaces before it.
        "x | y\n-|-\n    # h\nc | d\n    - e | f",
        "- a |\n  -|\n      > b\n      ```",
    ] {
        let split = nagira_markdown::split(text);
        let piece = split.pieces.iter();
        let mut tables = piece.filter(|piece| piece.kind == nagira_markdown::PieceKind::Table);
        let found = tables
            .next()
            .and_then(|table| table_of(text, table, &split.definitions));
        let whole = items(&parse(text)).into_iter().find_map(|item| match item {
            Item::Table(table) => Some(table),
            Item::Row(_) => None,
        });
        let drawn = |table: Option<Table>| {
            table.map(|table| (table.depth, table.alignments, table.head, table.rows))
        };
        assert_eq!(drawn(found), drawn(whole), "{text:?}");
    }
}

#[test]
fn a_task_box_knows_its_place_in_the_row_and_in_the_source() {
    for (text, expected) in [
        ("- [ ] a\n", vec![("\u{2610}", "[ ]")]),
        ("> 12. [X] **b**\n", vec![("\u{2611}", "[X]")]),
        ("- é\n  - [ ] c\n", vec![("\u{2610}", "[ ]")]),
        // What follows a box is text.
        ("- [ ] - [x] d\n", vec![("\u{2610}", "[ ]")]),
        ("- - [x] e\n", vec![("\u{2611}", "[x]")]),
        ("- a\n", vec![]),
    ] {
        let items = items(&parse(text));
        let part =
            |of: &str, range: ByteRange| of[range.start as usize..range.end as usize].to_owned();
        let boxes = items.iter().flat_map(|item| match item {
            Item::Row(row) => row
                .boxes
                .iter()
                .map(|task| (part(&row.text, task.at), part(text, task.source)))
                .collect(),
            Item::Table(_) => Vec::new(),
        });
        let boxes: Vec<_> = boxes.collect();
        let boxes: Vec<_> = boxes
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        assert_eq!(boxes, expected, "{text:?}");
    }
}

#[test]
fn an_image_knows_its_place_in_the_row() {
    let text = "- a ![b](c%20d \"e\") [![*f*](g)](h)\n\n![][i]\n\n| ![j](k) |\n|---|\n\n[i]: l";
    let items = items(&parse(text));
    let images = items.iter().flat_map(|item| {
        let (text, images) = match item {
            Item::Row(row) => (&row.text, &row.images),
            Item::Table(table) => (&table.head[0].text, &table.head[0].images),
        };
        images.iter().map(|image| {
            let shown = &text[image.range.start as usize..image.range.end as usize];
            (shown, &*image.dest, image.alt.as_str())
        })
    });
    let expected = [
        ("[image: b]", "c%20d", "b"),
        ("[image: f]", "g", "f"),
        ("[image]", "l", ""),
        ("[image: j]", "k", "j"),
    ];
    assert_eq!(images.collect::<Vec<_>>(), expected);
}

#[test]
fn a_row_says_its_language() {
    let language = |markdown: &str| {
        let rows = row_items(markdown);
        assert_eq!(rows.len(), 1, "{markdown:?}");
        rows[0].language
    };
    for (markdown, info) in [
        ("---\na: b\n---\n", "yaml"),
        ("+++\na = 1\n+++\n", "toml"),
        ("<div>\n</div>\n", "html"),
        ("```rust\na\n```\n", "rust"),
        ("```mermaid\na\n```\n", "mermaid"),
        ("```math\na\n```\n", "math"),
    ] {
        let expected = Language::of_info(info).expect("a language");
        assert_eq!(language(markdown), Some(expected), "{markdown:?}");
    }
    for markdown in ["```\na\n```\n", "    a\n", "a\n"] {
        assert_eq!(language(markdown), None, "{markdown:?}");
    }
}

#[test]
fn a_paragraph_is_a_row_by_itself() {
    let text = "> - ![a][b]\n>   ![c](d)\n\n[B]: e";
    let split = nagira_markdown::split(text);
    let row = row_of(text, &split.pieces[0], &split.definitions).expect("a row");
    assert_eq!(row.depth, 0);
    let dests: Vec<_> = row.images.iter().map(|image| &*image.dest).collect();
    assert_eq!(dests, ["e", "d"]);
}

#[test]
fn an_image_by_reference_leads_where_its_definition_does() {
    let long = format!("data:{}", "A".repeat(10_000));
    for (written, dest) in [
        ("a%20b.png?c&amp;d", "a%20b.png?c&d"),
        ("<a (b> 'title'", "a (b"),
        (r"<a\\b\<c\>&amp;amp;>", r"a\b<c>&amp;"),
        ("<a&#10;b&#13;>", "a\nb\r"),
        ("<>", ""),
        (long.as_str(), ""),
    ] {
        let text = format!("![x][É]\n\n| ![x][é] |\n|---|\n\n[é]: {written}\n[other]: o");
        let split = nagira_markdown::split(&text);
        let [first, table, ..] = split.pieces.as_slice() else {
            panic!("two pieces");
        };
        let row = row_of(&text, first, &split.definitions).expect("a row");
        assert_eq!(&*row.images[0].dest, dest, "{written}");
        let table = table_of(&text, table, &split.definitions).expect("a table");
        assert_eq!(&*table.head[0].images[0].dest, dest, "{written}");
    }
}

/// The links of `item`, or of its cell `cell`: the text of each, and its address.
fn links_in(item: &Item, cell: Option<usize>) -> Vec<(&str, &str)> {
    let text = match (item, cell) {
        (Item::Row(row), _) => &row.text,
        (Item::Table(table), Some(cell)) => {
            let cells = table.head.iter().chain(table.rows.iter().flatten());
            &cells.collect::<Vec<_>>()[cell].text
        }
        (Item::Table(_), None) => panic!("which cell?"),
    };
    let links = item.links(cell).iter();
    let of = |link: &Link| (link.range.start as usize, link.range.end as usize);
    links
        .map(|link| (&text[of(link).0..of(link).1], &*link.dest))
        .collect()
}

#[test]
fn a_link_knows_its_place_in_the_row() {
    let items = reading_items(
        "x [a **b** $c$](d) y\n\n*[a](b&amp;c \"t\")* [![d](e)](f) <g@h.i> www.j.k\n\n$$l$$ [m](n)",
    );
    assert_eq!(links_in(&items[0], None), [("a b $c$", "d")]);
    let expected = [
        ("a", "b&c"),
        ("[image: d]", "f"),
        ("g@h.i", "mailto:g@h.i"),
        ("www.j.k", "http://www.j.k"),
    ];
    assert_eq!(links_in(&items[1], None), expected);
    assert_eq!(links_in(&items[2], None), []);
    assert_eq!(links_in(&items[3], None), [("m", "n")]);
}

#[test]
fn a_marker_moves_the_links() {
    let items = items(&parse("- [a](b)\n- [x] 1. c [d](e)"));
    assert_eq!(links_in(&items[0], None), [("a", "b")]);
    assert_eq!(links_in(&items[1], None), [("d", "e")]);
}

#[test]
fn cells_have_links_too() {
    let items = items(&parse(
        "|[a](b)|c|\n|-|-|\n|d|e [f](g)|\n|h|\n\n---\n\n```\n[a](b)\n```",
    ));
    let table = &items[0];
    assert_eq!(links_in(table, Some(0)), [("a", "b")]);
    assert_eq!(links_in(table, Some(3)), [("f", "g")]);
    // The last cell is not written. What is not there has no links.
    for cell in [1, 2, 4, 5] {
        assert_eq!(links_in(table, Some(cell)), [], "{cell}");
    }
    assert_eq!(table.links(Some(6)), []);
    assert_eq!(table.links(None), []);
    assert_eq!(items[1].links(None), []);
    assert_eq!(items[2].links(None), []);
    assert_eq!(items[2].links(Some(0)), []);
}

#[test]
fn a_link_without_text_or_address_is_none() {
    let rows = row_items("[](a) [b]() [c](<>)");
    assert_eq!(rows[0].links, []);
    let colored = rows[0].spans.iter().filter(|s| s.style == Style::Link);
    assert_eq!(colored.count(), 3);
}

#[test]
fn links_after_the_limit_have_only_the_color() {
    let text = "[a](b) ".repeat(MAX_LINKS + 1);
    for text in [text.clone(), format!("|{text}|\n|-|")] {
        let items = items(&parse(&text));
        let spans = match &items[0] {
            Item::Row(row) => &row.spans,
            Item::Table(table) => &table.head[0].spans,
        };
        assert_eq!(items[0].links(Some(0)).len(), MAX_LINKS);
        assert_eq!(spans.len(), MAX_LINKS + 1);
    }
}

#[test]
fn links_and_images_share_the_address_of_a_definition() {
    // The formula has the texts read again.
    let text = "[a][r] ![b][r] ".repeat(500);
    let text = format!("$x$ {text}\n\n# [c][R]\n\n|[d][r]|\n|-|\n\n$$e$$ [f][r]\n\n[r]: dest");
    let items = reading_items(&text);
    let mut dests = Vec::new();
    for item in &items {
        dests.extend(item.links(Some(0)).iter().map(|link| &link.dest));
        if let Item::Row(row) = item {
            dests.extend(row.images.iter().map(|image| &image.dest));
        }
    }
    assert_eq!(dests.len(), 1_003);
    assert!(dests.iter().all(|dest| Arc::ptr_eq(dest, dests[0])));
}
