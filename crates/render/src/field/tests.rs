use nagira_markdown::split;

use super::*;

/// The field of each piece of `text`.
fn fields(text: &str) -> Vec<Field> {
    let split = split(text);
    split
        .pieces
        .iter()
        .map(|piece| field(text, piece, &split.definitions))
        .collect()
}

/// The field of the first piece of `text`.
fn first(text: &str) -> Field {
    fields(text).remove(0)
}

/// The text of `field` without what is hidden.
fn shown(field: &Field) -> String {
    let mut out = field.text.clone();
    for hidden in field.hidden.iter().rev() {
        out.replace_range(hidden.start as usize..hidden.end as usize, "");
    }
    out
}

/// The shown text of the first piece of `text`.
fn shows(text: &str) -> String {
    shown(&first(text))
}

/// The styled text of `field`.
fn styled(field: &Field) -> Vec<(&str, Style)> {
    field
        .spans
        .iter()
        .map(|span| {
            let range = span.range.start as usize..span.range.end as usize;
            (&field.text[range], span.style)
        })
        .collect()
}

#[test]
fn the_syntax_is_hidden() {
    for (text, expected) in [
        ("## a **b** ##\n", "a b"),
        ("Title\n===\n", "Title"),
        ("- [x] a\n", "a"),
        ("[a](b)", "a"),
        ("`a`", "a"),
        ("> `a\n> b`\n", "a b"),
    ] {
        assert_eq!(shows(text), expected, "{text:?}");
    }
    assert_eq!(styled(&first("## a **b** ##\n")), [("b", Style::Strong)]);
    assert_eq!(styled(&first("[a](b)")), [("a", Style::Link)]);
    assert_eq!(styled(&first("`a`")), [("a", Style::Code)]);
}

#[test]
fn spaces_at_the_end_show() {
    assert_eq!(shows("a \n"), "a ");
    assert_eq!(shows("## **a**  ##\n"), "a ");
}

#[test]
fn a_wrapped_paragraph_shows_spaces() {
    let field = first("> a\r\n> b\r\n");
    assert_eq!(shown(&field), "a b");
    let unit = Unit {
        range: ByteRange::new(1, 5),
        kind: UnitKind::Break,
    };
    assert_eq!(field.units, [unit]);
}

#[test]
fn a_hard_break_shows_a_line_break() {
    for text in ["a  \r\nb", "a\\\r\nb"] {
        let field = first(text);
        assert_eq!(shown(&field), "a\nb");
        assert_eq!(field.units.len(), 1);
        assert_eq!(field.units[0].kind, UnitKind::Break);
    }
}

#[test]
fn escapes_and_entities_show_their_character() {
    for (text, expected) in [("\\*", "*"), ("&eacute;", "é")] {
        let field = first(text);
        assert_eq!(shown(&field), expected);
        let unit = Unit {
            range: ByteRange::new(0, text.len() as u32),
            kind: UnitKind::Character,
        };
        assert_eq!(field.units, [unit]);
    }
}

#[test]
fn an_entity_longer_than_its_source_shows_as_written() {
    let field = first("&nGt;");
    assert_eq!(shown(&field), "&nGt;");
    assert_eq!(field.units, []);
}

#[test]
fn code_shows_its_lines_without_the_fences() {
    for (text, expected) in [
        ("```\na\n\nb\n```\n", "a\n\nb"),
        ("```\na\n\n```\n", "a\n"),
        ("- ```\n  a\n   b\n  ```\n", "a\n b"),
        ("> ```\n> a\n> b\n> ```\n", "a\nb"),
        ("  ```\n   a\n b\n  ```\n", " a\nb"),
        ("```\na\nb\n", "a\nb\n"),
        ("    a\n\n      b\n", "a\n\n  b"),
        ("-      a\n       b\n", " a\n b"),
    ] {
        for ending in ["\n", "\r\n", "\r"] {
            assert_eq!(shows(&text.replace('\n', ending)), expected, "{text:?}");
        }
    }
}

#[test]
fn the_pieces_of_a_long_block_show_all_of_it() {
    let code = "a\n\n".repeat(100);
    let fields = fields(&format!("```\n{code}```\n"));
    assert!(fields.len() > 1);
    let shown: Vec<_> = fields.iter().map(shown).collect();
    assert_eq!(shown.join("\n") + "\n", code);
}

#[test]
fn raw_html_and_source_show_as_written() {
    assert_eq!(shows("> <div>\n>  *x*\n"), "<div>\n *x*");
    assert_eq!(shows("> [a]: x\n> [b]: y\n"), "[a]: x\n[b]: y");
    assert_eq!(shows("a <b>c</b>"), "a <b>c</b>");
    assert_eq!(shows("> <b\n> c>"), "<b\nc>");
}

#[test]
fn an_image_is_one_unit() {
    let field = first("a ![b *c*](d)");
    assert_eq!(shown(&field), "a ");
    let image = UnitKind::Image { alt: "b c".into() };
    assert_eq!(field.units.len(), 1);
    assert_eq!(field.units[0].kind, image);
}

#[test]
fn a_formula_is_one_unit() {
    let math = |field: &Field| -> Vec<(u32, u32, String, bool)> {
        let units = field.units.iter();
        let math = units.filter_map(|unit| match &unit.kind {
            UnitKind::Math { tex, is_apart, .. } => {
                Some((unit.range.start, unit.range.end, tex.clone(), *is_apart))
            }
            _ => None,
        });
        math.collect()
    };
    let is = |text: &str, wanted: &str, formulas: &[(u32, u32, &str, bool)]| {
        let field = first(text);
        assert_eq!(shown(&field), wanted, "{text:?}");
        let formulas = formulas.iter();
        let formulas: Vec<_> = formulas
            .map(|&(a, b, tex, own)| (a, b, tex.to_owned(), own))
            .collect();
        assert_eq!(math(&field), formulas, "{text:?}");
    };
    is("a $x$", "a ", &[(2, 5, "x", false)]);
    is("a **$`x`$** b", "a  b", &[(4, 9, "x", false)]);
    is("> $$\n> x\n> $$", "", &[(0, 11, "\nx\n", false)]);
    is("a $$x$$ b", "a  b", &[(2, 7, "x", true)]);
    is("a *$$x$$* b", "a  b", &[(3, 8, "x", false)]);
    is("# a $$x$$", "a ", &[(2, 7, "x", false)]);
    is("costs $5-$10", "costs $5-$10", &[]);
    for (text, wanted) in [
        ("[a $x$](u)", 1..6),
        ("[$x$ a](u)", 1..6),
        ("[$x$](u)", 1..4),
        ("[a](u) $x$", 1..2),
    ] {
        let spans = first(text).spans;
        let link = spans.first().expect("a link");
        assert_eq!(
            (link.range.start, link.range.end),
            (wanted.start, wanted.end),
            "{text:?}"
        );
    }
    let text = "| $a\\|b$ |\n|---|";
    let definitions = split(text).definitions;
    let field = cell_field(text, ByteRange::new(2, 8), &definitions);
    assert_eq!(math(&field), [(0, 6, "a|b".to_owned(), false)]);
}

#[test]
fn a_piece_without_text_shows_nothing() {
    for text in [
        "```\n```\n",
        "```",
        "#\n",
        "# \n",
        "- \n",
        ">\n",
        "***\n",
        "|a|\n|-|\n",
    ] {
        assert_eq!(shows(text), "", "{text:?}");
    }
}

#[test]
fn a_cell_shows_its_text() {
    let table = |cell: &str| format!("| {cell} | b |\n|---|---|\n");
    for (cell, expected) in [
        ("a **b**", "a b"),
        ("a\\|b", "a|b"),
        ("`a\\|b` c", "a|b c"),
        ("**a\\|** \\|", "a| |"),
        ("a\\\\|b", "a|b"),
        ("[a](b\\|c) d", "a d"),
        ("![a\\|b](c)\\|", "|"),
        ("&amp;\\|\\*", "&|*"),
        ("# a", "# a"),
        ("- a", "- a"),
    ] {
        let text = table(cell);
        let split = split(&text);
        let grid = nagira_markdown::Grid::of(&text, &split.pieces[0]).expect("a table");
        let content = grid.cell(0, 0).expect("a cell").content;
        let field = cell_field(&text, content, &split.definitions);
        assert_eq!(field.text.len(), cell.len(), "{cell:?}");
        assert_eq!(shown(&field), expected, "{cell:?}");
        let table = crate::table_of(&text, &split.pieces[0], &split.definitions);
        let read = table.expect("a table").head.remove(0);
        if read.images.is_empty() {
            assert_eq!(read.text, expected, "{cell:?}");
        }
        for unit in &field.units {
            let (start, end) = (unit.range.start as usize, unit.range.end as usize);
            assert!(
                end - start > 1 && field.text.is_char_boundary(start),
                "{cell:?}"
            );
            assert!(field.text.is_char_boundary(end), "{cell:?}");
        }
    }
}

#[test]
fn a_pipe_in_a_cell_is_one_unit_with_its_backslash() {
    let text = "x **a\\|b**";
    let field = cell_field(
        text,
        ByteRange::new(2, text.len() as u32),
        &Definitions::default(),
    );
    let units: Vec<_> = field.units.iter().map(|unit| unit.range).collect();
    assert_eq!(units, [ByteRange::new(3, 5)]);
    assert_eq!(styled(&field), [("a| b", Style::Strong)]);
}
