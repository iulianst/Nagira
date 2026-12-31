//! A field shows what Read mode shows, for every fixture file and for generated documents.

use nagira_core::ByteRange;
use nagira_markdown::edit::{IMAGE, read};
use nagira_markdown::{
    Block, InlineKind, Piece, PieceKind, Place, Split, inlines, parse, parse_for_reading, split,
};
use nagira_render::{Field, Item, Role, Span, UnitKind, field, items};
use proptest::prelude::*;

#[path = "../../markdown/tests/common/mod.rs"]
mod common;

/// Each character that shows, with the styles on it.
type Shown = Vec<(char, Vec<String>)>;

/// The characters of `text` that are not in `hidden`. Every line break is a `\n`.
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
    out
}

/// `shown` without the spaces at its end.
fn trim(mut shown: Shown) -> Shown {
    while matches!(shown.last(), Some((' ' | '\t', _))) {
        shown.pop();
    }
    shown
}

/// `read` without the words that stand for the images of `field`, which hides them.
fn without_images(mut read: Shown, field: &Field) -> Shown {
    let mut from = 0;
    for unit in &field.units {
        let UnitKind::Image { alt } = &unit.kind else {
            continue;
        };
        let words = match alt.as_str() {
            "" => "[image]".to_owned(),
            alt => format!("[image: {alt}]"),
        };
        let words: Vec<char> = words.chars().collect();
        let found = (from..read.len()).find(|&at| {
            let rest = read[at..].iter().map(|(character, _)| character);
            read.len() - at >= words.len() && rest.zip(&words).all(|(a, b)| a == b)
        });
        if let Some(at) = found {
            read.drain(at..at + words.len());
            from = at;
        }
    }
    read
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
                        InlineKind::Character(shown) => {
                            shown.len() > (inline.range.end - inline.range.start) as usize
                        }
                        _ => false,
                    })
        }
        _ => content.contains('\0'),
    }
}

/// The text of code or HTML. A line of only spaces is empty: Read mode keeps the indent of an item
/// in it. With tabs, the spaces before each line are left out: a tab can be partly indent.
fn code(shown: &Shown, tabs: bool) -> String {
    let text: String = shown.iter().map(|(character, _)| *character).collect();
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| match line.trim_start() {
            "" => "",
            rest if tabs => rest,
            _ => line,
        })
        .collect();
    lines.join("\n")
}

fn check(text: &str) -> Result<(), String> {
    let split = split(text);
    let mut blocks = Vec::new();
    // Only Read mode has links for plain addresses.
    let has_addresses = text.contains("://") || text.contains("www.") || text.contains('@');
    if has_addresses && !text.contains('$') {
        leaves(&parse(text), &mut blocks);
    } else {
        leaves(&parse_for_reading(text), &mut blocks);
    }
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
        let items = items(std::slice::from_ref(block));
        let rows: Option<Vec<_>> = items
            .iter()
            .map(|item| match item {
                Item::Row(row) => Some(row),
                Item::Table(_) => None,
            })
            .collect();
        let Some(rows) = rows else {
            continue;
        };
        if skip {
            continue;
        }
        // Both hide the formulas. One with a line of its own cuts the text, and has no blanks beside it.
        let is_cut = rows.len() > 1;
        let read = rows.iter().flat_map(|row| {
            // The field of a `math` block has its code.
            let formulas = row.math.iter().filter(|_| row.role != Role::CodeBlock);
            let formulas: Vec<_> = formulas.map(|math| math.range).collect();
            shown(&row.text, &formulas, &row.spans)
        });
        let read: Shown = read.collect();
        let tabs = text.contains('\t');
        let same = match piece.kind {
            PieceKind::Paragraph | PieceKind::Heading(_) => {
                let (mut whole, mut read) =
                    (trim(whole.clone()), trim(without_images(read, &field)));
                if is_cut {
                    for shown in [&mut whole, &mut read] {
                        shown.retain(|(character, _)| !character.is_whitespace());
                    }
                }
                whole == read
            }
            _ => {
                let (whole, read) = (code(&whole, tabs), code(&read, tabs));
                // An editor also shows the line that text can go on after.
                let open = piece.content.end as usize == text.len();
                whole == read || (open && whole.strip_suffix('\n') == Some(&read))
            }
        };
        if !same {
            return Err(format!(
                "{piece:?}\nfield {field:?}\nread {rows:?}\nof {text:?}"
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

/// The characters an edit works on, in the form of [`shown`]. A field hides its images.
fn edited(text: &str, piece: &Piece, split: &Split) -> Shown {
    let reading = read(text, piece, &split.definitions);
    let mut out = Shown::new();
    for character in reading.shown.iter().filter(|shown| shown.text != IMAGE) {
        let [strong, emphasis, struck] = character.formats;
        let mut styles: Vec<_> = [
            (character.code, "Code"),
            (emphasis, "Emphasis"),
            (character.link, "Link"),
            (struck, "Strikethrough"),
            (strong, "Strong"),
        ]
        .into_iter()
        .filter_map(|(marks, style)| marks.map(|_| style.to_owned()))
        .collect();
        styles.dedup();
        out.extend(character.text.chars().map(|text| (text, styles.clone())));
    }
    out
}

/// Checks that edits see the characters and formats that the field shows.
fn check_edited(text: &str) -> Result<(), String> {
    let split = split(text);
    for piece in &split.pieces {
        if !matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_)) {
            continue;
        }
        let field = field(text, piece, &split.definitions);
        let mut wanted = shown(&field.text, &field.hidden, &field.spans);
        for (_, styles) in &mut wanted {
            styles.dedup();
        }
        let edited = edited(text, piece, &split);
        if trim(edited.clone()) != trim(wanted.clone()) {
            return Err(format!("{edited:?}\nfield {wanted:?}\nof {text:?}"));
        }
    }
    Ok(())
}

#[test]
fn edits_see_what_the_field_shows_in_every_file() {
    for (name, text) in common::files() {
        check_edited(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
    }
}

#[test]
fn edits_see_a_line_break_at_the_end_of_code() {
    for text in ["- `a\n  ` b", "> `a\r\n> ` b", "- b` \n     `c"] {
        assert_eq!(check_edited(text), Ok(()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn edits_see_what_the_field_shows(text in common::nested()) {
        prop_assert_eq!(check_edited(&text), Ok(()));
    }
}
