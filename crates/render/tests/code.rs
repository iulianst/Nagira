//! Code has the same colors in both modes, for every fixture file and for generated documents.

use nagira_core::ByteRange;
use nagira_markdown::{Piece, PieceKind, Place, Split, parse, split};
use nagira_render::{Code, CodeKind, Item, Role, Row, field, items};
use proptest::prelude::*;

#[path = "../../markdown/tests/common/mod.rs"]
mod common;

/// The text of each part that has a color, without the blanks around it, and its kind.
type Colored = Vec<(String, CodeKind)>;

const BLANKS: [char; 4] = [' ', '\t', '\r', '\n'];

/// What of `code` has a color in the range `part` of `source`. Parts that are blank do not show.
fn colored(source: &str, code: &Code, part: ByteRange) -> Colored {
    let shown = &source[part.start as usize..part.end as usize];
    let spans = code.spans();
    code.placed(&spans, part)
        .map(|span| {
            let text = &shown[span.range.start as usize..span.range.end as usize];
            (text.trim_matches(BLANKS).to_owned(), span.kind)
        })
        .filter(|(text, _)| !text.is_empty())
        .collect()
}

/// The lines of `code` without the blanks before them, and without the blank ones at the end.
fn lines(code: Option<&Code>) -> Vec<&str> {
    let text = code.map_or("", Code::text).trim_end_matches(BLANKS);
    text.split('\n')
        .map(|line| line.trim_start_matches(BLANKS))
        .collect()
}

/// What has a color in the fields of the block that starts with the piece at `first`.
fn colored_in_fields(
    text: &str,
    split: &Split,
    first: usize,
    code: &Code,
) -> Result<Colored, String> {
    let mut out = Colored::new();
    let spans = code.spans();
    for piece in &split.pieces[first..] {
        let hidden = field(text, piece, &split.definitions).hidden;
        for span in code.placed(&spans, piece.content) {
            let is_in =
                |range: &&ByteRange| range.start < span.range.end && span.range.start < range.end;
            if let Some(range) = hidden.iter().find(is_in) {
                return Err(format!("{span:?} is in the hidden {range:?} of {piece:?}"));
            }
        }
        out.extend(colored(text, code, piece.content));
        if matches!(piece.place, Place::Only | Place::Last) {
            break;
        }
    }
    Ok(out)
}

/// Checks that the block that starts with the piece at `first` has the colors of `row`.
fn check_block(text: &str, split: &Split, first: usize, row: &Row) -> Result<(), String> {
    let read = row
        .language
        .and_then(|language| Code::of_text(language, &row.text));
    let edited = Code::of_piece(text, &split.pieces, first);
    let language = edited.as_ref().map(Code::language);
    if language.is_some() && language != row.language {
        return Err(format!("{language:?} is not {:?}", row.language));
    }
    let (in_read, in_edit) = (lines(read.as_ref()), lines(edited.as_ref()));
    if in_read != in_edit {
        return Err(format!("read {in_read:?}\nedit {in_edit:?}"));
    }
    let whole = ByteRange::new(0, row.text.len() as u32);
    let in_read = read.map_or_else(Colored::new, |code| colored(&row.text, &code, whole));
    let in_edit = match &edited {
        Some(code) => colored_in_fields(text, split, first, code)?,
        None => Colored::new(),
    };
    if in_read != in_edit {
        return Err(format!("read {in_read:?}\nedit {in_edit:?}"));
    }
    Ok(())
}

/// Whether `piece` starts a block of code or HTML.
fn starts_code(piece: &Piece) -> bool {
    matches!(piece.kind, PieceKind::Code(_) | PieceKind::Html)
        && matches!(piece.place, Place::Only | Place::First)
}

fn check(text: &str) -> Result<(), String> {
    let items = items(&parse(text));
    let rows: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::Row(row) if matches!(row.role, Role::CodeBlock | Role::Diagram) => Some(row),
            _ => None,
        })
        .collect();
    let split = split(text);
    let firsts: Vec<_> = (0..split.pieces.len())
        .filter(|&index| starts_code(&split.pieces[index]))
        .collect();
    if rows.len() != firsts.len() {
        return Err(format!("{rows:?}\nare not {firsts:?}\nof {text:?}"));
    }
    for (row, first) in rows.into_iter().zip(firsts) {
        check_block(text, &split, first, row)
            .map_err(|problem| format!("{problem}\n{:?}\nof {text:?}", split.pieces[first]))?;
    }
    Ok(())
}

/// `text` with tokens in its code, and a language for more of it.
fn with_code(text: &str) -> String {
    text.replace("```\r", "```rust\r")
        .replace("```\n", "```rust\n")
        .replace("code", "let a = \"b")
        .replace("\tin", "\tc\"; // d")
}

#[test]
fn both_modes_have_the_same_colors_in_every_file() {
    for (name, text) in common::files() {
        check(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn both_modes_have_the_same_colors(text in common::nested()) {
        prop_assert_eq!(check(&with_code(&text)), Ok(()));
    }
}
