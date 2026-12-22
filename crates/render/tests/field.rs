//! A field shows what Read mode shows, for every fixture file and for generated documents.

use nagira_core::ByteRange;
use nagira_markdown::{Block, InlineKind, Piece, PieceKind, Place, Split, inlines, parse, split};
use nagira_render::{Field, Item, Span, field, items};
use proptest::prelude::*;

#[path = "../../markdown/tests/common/mod.rs"]
mod common;

/// Each character that shows, with the styles on it.
type Shown = Vec<(char, Vec<String>)>;

/// The characters of `text` that are not in `hidden`. Every line break is a `\n`, and spaces at the
/// end are left out.
fn shown(text: &str, hidden: &[ByteRange], spans: &[Span]) -> Shown {
    let within =
        |range: ByteRange, at: usize| (range.start as usize..range.end as usize).contains(&at);
    let mut out: Shown = Vec::new();
    for (at, character) in text.char_indices() {
        if hidden.iter().any(|range| within(*range, at)) {
            continue;
        }
        let mut styles: Vec<_> = spans
            .iter()
            .filter(|span| within(span.range, at))
            .map(|span| format!("{:?}", span.style))
            .collect();
        styles.sort();
        match character {
            '\r' if text[at..].starts_with("\r\n") => {}
            '\r' => out.push(('\n', styles)),
            _ => out.push((character, styles)),
        }
    }
    while out
        .last()
        .is_some_and(|(last, _)| matches!(last, ' ' | '\t'))
    {
        out.pop();
    }
    out
}

/// Checks the shape of a field: its ranges, and its text outside units.
fn check_shape(source: &str, field: &Field) -> Result<(), String> {
    if field.text.len() != source.len() {
        return Err("another length".into());
    }
    let mut end = None;
    for hidden in &field.hidden {
        if hidden.start >= hidden.end || end.is_some_and(|end| end >= hidden.start) {
            return Err(format!("hidden {hidden:?}"));
        }
        end = Some(hidden.end);
    }
    let units = field.units.iter().map(|unit| unit.range);
    for range in units.clone().chain(field.hidden.iter().copied()) {
        let range = range.start as usize..range.end as usize;
        if field.text.get(range.clone()).is_none() {
            return Err(format!("{range:?} is inside a character"));
        }
    }
    for range in units.clone() {
        if source
            .get(range.start as usize..range.end as usize)
            .is_none()
        {
            return Err(format!("{range:?} is inside a character of the source"));
        }
    }
    for span in &field.spans {
        let range = span.range.start as usize..span.range.end as usize;
        if range.is_empty() || field.text.get(range.clone()).is_none() {
            return Err(format!("span {range:?}"));
        }
    }
    let same = (0..source.len()).all(|at| {
        let (was, is) = (source.as_bytes()[at], field.text.as_bytes()[at]);
        let mut units = units.clone();
        was == is
            || (was, is) == (b'\r', b'\n')
            || units.any(|unit| (unit.start as usize..unit.end as usize).contains(&at))
    });
    if same {
        Ok(())
    } else {
        Err("other text".into())
    }
}

/// The blocks that hold no others, in order, without the empty paragraph of an empty task.
fn leaves<'a>(blocks: &[Block<'a>], out: &mut Vec<Block<'a>>) {
    for block in blocks {
        match block {
            Block::Quote { blocks, .. } => leaves(blocks, out),
            Block::List { items, .. } => {
                for item in items {
                    leaves(&item.blocks, out);
                }
            }
            Block::Paragraph { inlines, .. } if inlines.is_empty() => {}
            _ => out.push(block.clone()),
        }
    }
}

/// Whether Read mode shows `piece` in another way on purpose.
fn differs(text: &str, piece: &Piece, split: &Split) -> bool {
    let content = &text[piece.content.start as usize..piece.content.end as usize];
    match piece.kind {
        PieceKind::Paragraph | PieceKind::Heading(_) => {
            content.contains('\0')
                || inlines(text, piece, &split.definitions)
                    .iter()
                    .any(|inline| match &inline.kind {
                        InlineKind::Image { .. } => true,
                        InlineKind::Character(shown) => {
                            shown.len() > (inline.range.end - inline.range.start) as usize
                        }
                        _ => false,
                    })
        }
        // A tab that is only partly indent.
        _ => content.contains('\t') || content.contains('\0'),
    }
}

/// `shown` with nothing in the lines that have only spaces: Read mode keeps the indent of an item.
fn without_blank_lines(shown: &Shown) -> String {
    let text: String = shown.iter().map(|(character, _)| *character).collect();
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| if line.trim().is_empty() { "" } else { line })
        .collect();
    lines.join("\n")
}

fn check(text: &str) -> Result<(), String> {
    let split = split(text);
    let mut blocks = Vec::new();
    leaves(&parse(text), &mut blocks);
    let mut blocks = blocks.iter();
    let mut whole = Shown::new();
    let mut skip = false;
    for piece in &split.pieces {
        let field = field(text, piece, &split.definitions);
        let source = &text[piece.content.start as usize..piece.content.end as usize];
        check_shape(source, &field)
            .map_err(|problem| format!("{problem}\n{piece:?}\n{field:?}\nof {text:?}"))?;
        let definitions = piece.kind == PieceKind::Source && source.contains("]:");
        if definitions || piece.kind == PieceKind::Empty {
            continue;
        }
        if matches!(piece.place, Place::Only | Place::First) {
            whole.clear();
            skip = false;
        } else {
            whole.push(('\n', Vec::new()));
        }
        whole.extend(shown(&field.text, &field.hidden, &field.spans));
        skip |= differs(text, piece, &split) || piece.kind == PieceKind::Source;
        if matches!(piece.place, Place::First | Place::Middle) {
            continue;
        }
        let block = blocks.next().ok_or("a piece without a block")?;
        let Item::Row(row) = &items(std::slice::from_ref(block))[0] else {
            continue;
        };
        if skip {
            continue;
        }
        let read = shown(&row.text, &[], &row.spans);
        let same = match piece.kind {
            PieceKind::Paragraph | PieceKind::Heading(_) => whole == read,
            _ => without_blank_lines(&whole) == without_blank_lines(&read),
        };
        if !same {
            return Err(format!(
                "{piece:?}\nfield {field:?}\nread {row:?}\nof {text:?}"
            ));
        }
    }
    if blocks.next().is_some() {
        return Err(format!("a block without a piece in {text:?}"));
    }
    Ok(())
}

#[test]
fn every_file_shows_as_in_read_mode() {
    for (name, text) in common::files() {
        check(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn a_nested_document_shows_as_in_read_mode(text in common::nested()) {
        prop_assert_eq!(check(&text), Ok(()));
    }
}
