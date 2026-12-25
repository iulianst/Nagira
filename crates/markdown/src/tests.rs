use super::*;
use nagira_core::Source;

/// The source slice a byte range keys, for assertions.
fn slice_of(text: &str, range: ByteRange) -> &str {
    &text[range.start as usize..range.end as usize]
}

#[test]
fn headings_carry_their_level() {
    let text = "# One\n\n###### Six\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 2);
    match &blocks[0] {
        Block::Heading {
            level,
            range,
            inlines,
        } => {
            assert_eq!(*level, 1);
            // The heading range keys its source line, ATX marker included.
            assert_eq!(slice_of(text, *range).trim(), "# One");
            assert_eq!(flatten_text(inlines), "One");
        }
        other => panic!("expected a heading, got {other:?}"),
    }
    assert!(matches!(&blocks[1], Block::Heading { level: 6, .. }));
}

#[test]
fn paragraphs_keep_their_inline_structure() {
    let text = "**bold** *em* ~~strike~~ `code` [label](https://x.dev)\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 1);
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!("expected a paragraph");
    };
    // The spaces between elements are Text inlines; check the styled ones, in order.
    let styled: Vec<&str> = inlines
        .iter()
        .filter_map(|inline| match inline {
            Inline::Strong { .. } => Some("strong"),
            Inline::Emphasis { .. } => Some("emphasis"),
            Inline::Strikethrough { .. } => Some("strike"),
            Inline::Code(code) if code == "code" => Some("code"),
            Inline::Link { .. } => Some("link"),
            _ => None,
        })
        .collect();
    assert_eq!(styled, ["strong", "emphasis", "strike", "code", "link"]);
    let link = inlines.iter().find_map(|inline| match inline {
        Inline::Link { dest, inlines } => Some((dest, inlines)),
        _ => None,
    });
    let (dest, inlines) = link.expect("a link inline");
    assert_eq!(dest, "https://x.dev");
    assert_eq!(flatten_text(inlines), "label");
}

#[test]
fn nesting_is_kept_not_flattened() {
    // A list inside a quote inside a list must stay nested.
    let text = "- outer\n  > quoted\n  >\n  > - inner\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 1);
    let Block::List { items, .. } = &blocks[0] else {
        panic!("expected a list");
    };
    assert_eq!(items.len(), 1);
    // The item holds the loose quoted paragraph and the nested list, in order.
    let mut saw_quote = false;
    let mut saw_nested_list = false;
    for block in &items[0].blocks {
        match block {
            Block::Quote { blocks, .. } => {
                saw_quote = true;
                assert!(
                    blocks.iter().any(|b| matches!(b, Block::List { .. })),
                    "the quote must keep the nested list"
                );
            }
            Block::List { .. } => saw_nested_list = true,
            _ => {}
        }
    }
    assert!(saw_quote, "the quote must survive");
    let _ = saw_nested_list;
}

#[test]
fn ordered_lists_keep_their_start() {
    let blocks = parse("3. three\n4. four\n");
    let Block::List { ordered, items, .. } = &blocks[0] else {
        panic!("expected a list");
    };
    assert_eq!(*ordered, Some(3));
    assert_eq!(items.len(), 2);
}

#[test]
fn code_blocks_keep_their_text() {
    let text = "```rs\nfn main() {}\n```\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 1);
    match &blocks[0] {
        Block::CodeBlock { text, info, .. } => {
            assert_eq!(text.trim_end(), "fn main() {}");
            assert_eq!(info.as_deref(), Some("rs"));
        }
        other => panic!("expected a code block, got {other:?}"),
    }
}

#[test]
fn tables_keep_head_and_rows() {
    let text = "| a | b |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 1);
    match &blocks[0] {
        Block::Table { head, rows, .. } => {
            // head is the header row: two cells, each a list of inlines.
            assert_eq!(head.len(), 2);
            assert_eq!(flatten_text(&head[0]).trim(), "a");
            assert_eq!(flatten_text(&head[1]).trim(), "b");
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].len(), 2);
            assert_eq!(flatten_text(&rows[0][0]).trim(), "1");
            assert_eq!(flatten_text(&rows[1][1]).trim(), "4");
        }
        other => panic!("expected a table, got {other:?}"),
    }
}

#[test]
fn images_flatten_their_alt_text() {
    let text = "![the *alt*](x.png)\n";
    let blocks = parse(text);
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!("expected a paragraph");
    };
    assert!(matches!(&inlines[0], Inline::Image { alt, .. } if alt == "the alt"));
}

#[test]
fn thematic_breaks_become_blocks() {
    let blocks = parse("a\n\n---\n\nb\n");
    assert!(
        blocks
            .iter()
            .any(|b| matches!(b, Block::ThematicBreak { .. }))
    );
}

#[test]
fn quotes_wrap_their_blocks() {
    let blocks = parse("> quoted\n");
    assert_eq!(blocks.len(), 1);
    match &blocks[0] {
        Block::Quote { blocks, .. } => {
            assert_eq!(blocks.len(), 1);
            assert!(matches!(&blocks[0], Block::Paragraph { .. }));
        }
        other => panic!("expected a quote, got {other:?}"),
    }
}

#[test]
fn ranges_key_the_bom_less_text_of_a_loaded_source() {
    // A BOM on disk must not shift the ranges: they key the parsed text slice.
    let dir = std::env::temp_dir().join("nagira-markdown-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bom.md");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice("# Title\n\nbody\n".as_bytes());
    std::fs::write(&path, &bytes).unwrap();
    let source = Source::load(&path).unwrap();
    assert!(source.has_bom());
    let text = source.text();
    assert_eq!(text, "# Title\n\nbody\n");
    let blocks = parse(text);
    assert_eq!(blocks.len(), 2);
    match &blocks[0] {
        Block::Heading { range, .. } => assert_eq!(slice_of(text, *range).trim(), "# Title"),
        other => panic!("expected a heading, got {other:?}"),
    }
}

#[test]
fn crlf_documents_parse_with_ranges_into_the_text() {
    let text = "# Title\r\n\r\nbody\r\nmore\r\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 2);
    match &blocks[0] {
        Block::Heading { range, .. } => assert_eq!(slice_of(text, *range).trim(), "# Title"),
        other => panic!("expected a heading, got {other:?}"),
    }
    match &blocks[1] {
        Block::Paragraph { range, inlines } => {
            assert_eq!(flatten_text(inlines), "body more");
            let keyed = slice_of(text, *range);
            assert!(
                keyed.contains("body"),
                "the range must key the body: {keyed:?}"
            );
            assert!(
                keyed.contains("more"),
                "the range must key the soft break: {keyed:?}"
            );
        }
        other => panic!("expected a paragraph, got {other:?}"),
    }
}

#[test]
fn soft_breaks_reflow_as_spaces_and_hard_breaks_stay_line_breaks() {
    let text = "one\ntwo  \nthree\\\nfour\n\n- item\n  wrapped\n";
    let blocks = parse(text);
    let Block::Paragraph { inlines, .. } = &blocks[0] else {
        panic!("expected a paragraph");
    };
    assert_eq!(flatten_text(inlines), "one two\nthree\nfour");
    let Block::List { items, .. } = &blocks[1] else {
        panic!("expected a list");
    };
    let Block::Paragraph { inlines, .. } = &items[0].blocks[0] else {
        panic!("expected a list item paragraph");
    };
    assert_eq!(flatten_text(inlines), "item wrapped");
}

#[test]
fn html_is_kept_as_source() {
    let blocks = parse("<div>raw</div>\n\nReturns Vec<String> here\n");
    let Block::CodeBlock { text, .. } = &blocks[0] else {
        panic!("expected the HTML block as source, got {:?}", blocks[0]);
    };
    assert_eq!(text, "<div>raw</div>\n");
    let Block::Paragraph { inlines, .. } = &blocks[1] else {
        panic!("expected a paragraph");
    };
    assert_eq!(flatten_text(inlines), "Returns Vec<String> here");
}

#[test]
fn front_matter_is_one_source_block_and_later_ranges_stay_true() {
    let text = "---\r\ntitle: x\r\n---\r\n\r\n# Body\r\n";
    let blocks = parse(text);
    assert_eq!(blocks.len(), 2);
    assert!(matches!(&blocks[0], Block::CodeBlock { text, .. } if text == "title: x\r\n"));
    let Block::Heading { range, .. } = &blocks[1] else {
        panic!("expected a heading, got {:?}", blocks[1]);
    };
    assert_eq!(slice_of(text, *range).trim(), "# Body");
}

#[test]
fn a_rule_at_the_start_is_not_front_matter() {
    for text in [
        "---\n",
        "---\n\ntext\n\n---\n",
        "---\n# Slide 1\n\ntext\n\n---\nmore\n",
        "---\nplain words\n---\n",
    ] {
        assert!(
            matches!(parse(text)[0], Block::ThematicBreak { .. }),
            "{text:?}"
        );
    }
}

#[test]
fn front_matter_is_found_in_toml_and_with_cr_line_breaks() {
    for text in [
        "---\rtitle: x\r---\rbody\r",
        "+++\ntitle = 'x'\n+++\nbody\n",
    ] {
        assert!(
            matches!(parse(text)[0], Block::CodeBlock { .. }),
            "{text:?}"
        );
    }
}

#[test]
fn text_after_a_block_in_a_list_item_keeps_its_own_range() {
    let text = "- a\n  ```\n  x\n  ```\n  b\n";
    let blocks = parse(text);
    let Block::List { items, .. } = &blocks[0] else {
        panic!("expected a list");
    };
    let Some(Block::Paragraph { range, .. }) = items[0].blocks.last() else {
        panic!("expected the trailing text");
    };
    assert_eq!(slice_of(text, *range), "b");
}

#[test]
fn a_task_item_says_whether_it_is_checked() {
    for text in ["- [ ] a\n- [x] b\n- c\n", "- [ ] a\n\n- [x] b\n\n- c\n"] {
        let blocks = parse(text);
        let Block::List { items, .. } = &blocks[0] else {
            panic!("a list");
        };
        let tasks = items.iter().map(|item| {
            let task = item.task?;
            let range = task.range.start as usize..task.range.end as usize;
            Some((task.checked, &text[range]))
        });
        let expected = [Some((false, "[ ]")), Some((true, "[x]")), None];
        assert_eq!(tasks.collect::<Vec<_>>(), expected, "{text:?}");
    }
}

/// The first code block in `blocks`, also in a quote or an item.
fn first_code<'a, 'b>(blocks: &'b [Block<'a>]) -> Option<&'b Block<'a>> {
    blocks.iter().find_map(|block| match block {
        Block::CodeBlock { .. } => Some(block),
        Block::Quote { blocks, .. } => first_code(blocks),
        Block::List { items, .. } => items.iter().find_map(|item| first_code(&item.blocks)),
        _ => None,
    })
}

#[test]
fn a_code_block_knows_whether_it_is_closed() {
    for (text, expected) in [
        ("```\nA\n```\n", true),
        ("```\r\nA\r\n```\r\n", true),
        ("```\rA\r```\r", true),
        ("```\n```", true),
        ("~~~\nA\n~~~~  \n", true),
        ("> ```\n> A\n> ```\n", true),
        ("- a\n\n  ```\n  A\n  ```\n", true),
        ("---\na: b\n---\n", true),
        ("```", false),
        ("```\nA", false),
        ("```\nA\n\n", false),
        ("```\nA\n    ```\n", false),
        ("```\nA\n~~~\n", false),
        ("> ```\n> A\n\ntext\n", false),
        ("```\nA\n> ```\n", false),
        ("```\nx ```\n", false),
        ("    A\n", false),
        ("<pre>\nA\n</pre>\n", false),
    ] {
        let blocks = parse(text);
        let Some(Block::CodeBlock { closed, .. }) = first_code(&blocks) else {
            panic!("no code block in {text:?}");
        };
        assert_eq!(*closed, expected, "{text:?}");
    }
}
