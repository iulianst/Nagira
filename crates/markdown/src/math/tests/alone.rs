//! Compares the formulas of pieces that are read alone with those of the whole document.

use proptest::prelude::*;

use super::{document, leaves};
use crate::{
    CellText, Grid, Inline, InlineKind, InlineRange, PieceKind, Signs, inlines, parse_for_reading,
    split,
};

/// How a piece is read.
type Read = fn(&str, &crate::Piece, &crate::Definitions) -> Vec<InlineRange>;

/// The constructs of each piece and cell of `text`, with the text that their ranges are in.
fn alone(text: &str, read: Read) -> Vec<(String, Vec<InlineRange>)> {
    let split = split(text);
    let mut all = Vec::new();
    for piece in &split.pieces {
        if piece.kind != PieceKind::Table {
            all.push((text.to_owned(), read(text, piece, &split.definitions)));
            continue;
        }
        let grid = Grid::of(text, piece).expect("a table has a grid");
        for cell in grid.cells() {
            let cell = CellText::new(text, cell.content);
            let found = read(&cell.text, &cell.piece(), &split.definitions);
            all.push((cell.text, found));
        }
    }
    all
}

/// What Read mode shows of a paragraph, heading or cell.
#[derive(Default)]
struct Whole {
    formulas: Vec<(String, Signs)>,
    /// All of its text, without spaces.
    text: String,
}

impl Whole {
    fn add(&mut self, inlines: &[Inline<'_>]) {
        for inline in inlines {
            match inline {
                Inline::Math {
                    tex,
                    source,
                    is_display,
                } => {
                    let signs = signs(tex, source, *is_display);
                    self.formulas.push((tex.clone(), signs));
                }
                Inline::Text(text) | Inline::Html(text) => {
                    self.text.extend(text.split_whitespace());
                }
                Inline::Emphasis { inlines }
                | Inline::Strong { inlines }
                | Inline::Strikethrough { inlines }
                | Inline::Link { inlines, .. } => self.add(inlines),
                Inline::Code(_) | Inline::Image { .. } => {}
            }
        }
    }
}

fn signs(tex: &str, source: &str, is_display: bool) -> Signs {
    if is_display {
        Signs::Dollars
    } else if source.len() == tex.len() + "$$".len() {
        Signs::Dollar
    } else {
        let ticks = source[1..].bytes().take_while(|&byte| byte == b'`');
        Signs::Ticks(ticks.count() as u32)
    }
}

fn whole(text: &str) -> Whole {
    let mut whole = Whole::default();
    for inlines in leaves(&parse_for_reading(text)) {
        whole.add(inlines);
    }
    whole
}

/// Random documents, and ones in which each line is in the same quotes and items.
fn documents() -> impl Strategy<Value = String> {
    let containers = prop::sample::select(vec![
        ("> ", "> "),
        (">", ">"),
        ("- ", "  "),
        ("10. > ", "    > "),
        ("> - ", ">   "),
        ("-\t> ", "\t> "),
        ("- [ ] ", "  "),
    ]);
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    let within = (document(), containers, ending).prop_map(|(text, (first, next), ending)| {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        first.to_owned() + &text.replace('\n', &format!("{ending}{next}"))
    });
    prop_oneof![document(), within]
}

/// Documents that also have a plain web address with a `$`, which is no sign of a formula then.
fn documents_with_addresses() -> impl Strategy<Value = String> {
    let address = prop::sample::select(vec![
        "https://a.b/$",
        " www.a.b/$x$ ",
        "$http://a.b/$x",
        "https://a.b/`$",
        "(https://a.b/$)",
    ]);
    (documents(), address, documents()).prop_map(|(above, address, below)| above + address + &below)
}

#[test]
fn a_dollar_in_a_web_address_is_no_sign_in_the_field() {
    let text = "https://a.b/$x$ $y$";
    let [(_, found)] = &alone(text, inlines)[..] else {
        panic!("one paragraph");
    };
    let (tex, signs) = ("y".to_owned(), Signs::Dollar);
    assert_eq!(whole(text).formulas, [(tex.clone(), signs)]);
    let math = found
        .iter()
        .filter(|inline| matches!(inline.kind, InlineKind::Math { .. }));
    assert_eq!(math.count(), 1);
    assert!(
        !found
            .iter()
            .any(|inline| matches!(inline.kind, InlineKind::Link { .. }))
    );
}

/// In the document the `\|` parts the text of the cell, and the one read alone has no `\|`.
#[test]
fn a_null_character_in_a_cell_hides_no_formula() {
    let text = "|$`x`$\\|\0|\n|-|";
    let [(_, found)] = &alone(text, inlines)[..] else {
        panic!("one cell");
    };
    let (tex, signs) = ("x".to_owned(), Signs::Ticks(1));
    assert_eq!(whole(text).formulas, [(tex.clone(), signs)]);
    assert_eq!(found[0].kind, InlineKind::Math { tex, signs });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn the_field_has_the_formulas_of_read_mode(text in prop_oneof![documents(), documents_with_addresses()]) {
        let mut formulas = Vec::new();
        for (_, found) in alone(&text, inlines) {
            formulas.extend(found.into_iter().filter_map(|inline| match inline.kind {
                InlineKind::Math { tex, signs } => Some((tex, signs)),
                _ => None,
            }));
        }
        prop_assert_eq!(formulas, whole(&text).formulas);
    }

    /// The text around the formulas is at the ranges that it is said to be at.
    #[test]
    fn the_text_beside_formulas_is_that_of_read_mode(text in documents()) {
        // Read mode shows HTML as text.
        let text = text.replace('<', "");
        let mut shown = String::new();
        for (source, found) in alone(&text, inlines) {
            for inline in found {
                let range = inline.range.start as usize..inline.range.end as usize;
                match inline.kind {
                    InlineKind::Text => shown.extend(source[range].split_whitespace()),
                    InlineKind::Character(character) => shown.push_str(&character),
                    _ => {}
                }
            }
        }
        prop_assert_eq!(shown, whole(&text).text);
    }
}
