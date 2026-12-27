//! Code has the same colors and the same text to copy in both modes, for every fixture file and for generated documents.

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, normalize};
use nagira_markdown::{Piece, PieceKind, Place, Split, code_of, parse, split};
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

/// Gives `check_block` each block of code of `text`: its pieces, where it starts in them, and its row.
fn check_with(
    text: &str,
    check_block: impl Fn(&Split, usize, &Row) -> Result<(), String>,
) -> Result<(), String> {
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
        check_block(&split, first, row)
            .map_err(|problem| format!("{problem}\n{:?}\nof {text:?}", split.pieces[first]))?;
    }
    Ok(())
}

fn check(text: &str) -> Result<(), String> {
    check_with(text, |split, first, row| {
        check_block(text, split, first, row)
    })
}

/// Checks that both modes copy the same code of each block of `text`. `seen` gives what has to be the same of it.
fn check_copies(text: &str, seen: impl Fn(&str) -> String) -> Result<(), String> {
    check_with(text, |split, first, row| {
        let read = normalize(&row.text, LineEnding::Lf);
        let edited = code_of(text, &split.pieces, first);
        if seen(&read) == seen(&edited) {
            return Ok(());
        }
        Err(format!("read {read:?}\nedit {edited:?}"))
    })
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

#[test]
fn both_modes_have_the_same_code_in_every_file() {
    for (name, text) in common::files() {
        check_copies(&text, str::to_owned)
            .unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
    }
}

#[test]
fn both_modes_have_the_same_null_character_in_every_kind_of_code() {
    for text in [
        "---\na: \0\n---\n",
        "+++\na = \0\n+++\n",
        "```\n\0\n```",
        "    \0",
        "<div>\0",
    ] {
        assert_eq!(check_copies(text, str::to_owned), Ok(()));
        assert!(code_of(text, &split(text).pieces, 0).contains('\u{fffd}'));
    }
}

/// Lines of marks, fences and letters in any order.
fn fences() -> impl Strategy<Value = String> {
    let parts = vec![
        "```", "```", "~~~", "~~~~", "> ", "> ", "- ", "1. ", "\t", " ", "    ", "<div>", "<!--",
        "a", "b c", "é", "\0", "\n", "\n", "\n", "\n\n",
    ];
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    (
        prop::collection::vec(prop::sample::select(parts), 0..40),
        ending,
    )
        .prop_map(|(parts, ending)| parts.concat().replace('\n', ending))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn both_modes_have_the_same_code(text in prop_oneof![fences(), common::nested()]) {
        let without_blanks = |code: &str| code.replace(BLANKS, "");
        prop_assert_eq!(check_copies(&text, without_blanks), Ok(()));
    }

    #[test]
    fn both_modes_have_the_same_colors(text in common::nested()) {
        prop_assert_eq!(check(&with_code(&text)), Ok(()));
    }
}
