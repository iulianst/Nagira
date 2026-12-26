//! Text beside a formula is written as beside an image: what stays keeps its bold, links and code.

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{IMAGE as OBJECT, Kept, Shown, Spot, delete, insert, read};
use nagira_markdown::split;
use proptest::prelude::*;

/// A formula, and an image that stands for it.
const FORMULAS: [(&str, &str); 6] = [
    ("$f^*$", "![x](u)"),
    ("$a_{i}*b$", "![x](u)"),
    ("$\\frac{a}{2}$", "![x](u)"),
    ("$x$", "![x](u)"),
    ("$$x$$", "![x](u)"),
    ("$`x`$", "![x](u)"),
];
/// What stands beside it. The object is one more of the same.
const WORDS: [&str; 23] = [
    "$5 ",
    "a",
    "b c",
    "*x*",
    "**x y**",
    "~~x~~",
    "***x y***",
    "_x y_",
    "__x__",
    "`x y`",
    "[x y](u)",
    "**[x](u)**",
    " ",
    " ",
    " ",
    ".",
    "**",
    "*",
    "~~",
    "\n",
    "[",
    OBJECT,
    OBJECT,
];
const TYPED: [&str; 7] = ["s", "1", " ", ",", "é", "s t", "*"];
/// What the first line of the block starts with, and the later ones.
const PREFIXES: [(&str, &str); 4] = [("", ""), ("> ", "> "), ("- ", "  "), ("> 1. ", "> ")];

/// An edit beside a formula, or near it.
#[derive(Debug)]
struct Edit {
    /// How many characters are between them.
    away: usize,
    is_before: bool,
    /// What is typed there. Without it, the character there goes.
    new: Option<&'static str>,
}

impl Edit {
    /// What the edit makes of `text`, with the formula or image at byte `at`.
    fn of(&self, text: &str, at: usize) -> Option<String> {
        let split = split(text);
        let [piece] = split.pieces.as_slice() else {
            return None;
        };
        let shown = read(text, piece, &split.definitions).shown;
        let is_own = |shown: &Shown<'_>| shown.range.start == at && shown.text == OBJECT;
        let own = shown.iter().position(is_own)?;
        let other = if self.is_before {
            own.checked_sub(1 + self.away)?
        } else {
            own + 1 + self.away
        };
        let range = &shown.get(other)?.range;
        let range = ByteRange::new(range.start as u32, range.end as u32);
        let spot = Spot {
            text,
            ending: dominant(text),
            split: &split,
            piece: 0,
        };
        let kept = Kept::default();
        let edited = if let Some(new) = self.new {
            let place = if self.is_before {
                range.end
            } else {
                range.start
            };
            insert(spot, ByteRange::new(place, place), new, &kept)?
        } else {
            delete(spot, range, &kept)
        };
        let (made, _) = edited.made.apart_at(text, edited.caret);
        made.apply(text)
    }
}

/// `text` with the formulas that have the TeX of `formula` written like that one.
fn own_signs(text: &str, formula: &str) -> String {
    let tex = formula.trim_matches(['$', '`']);
    let mut out = String::new();
    let mut at = 0;
    for (own, _, (start, end)) in super::formulas(text) {
        out.push_str(&text[at..start as usize]);
        at = end as usize;
        out.push_str(if own == tex {
            formula
        } else {
            &text[start as usize..at]
        });
    }
    out + &text[at..]
}

/// The characters that `text` shows.
fn characters(text: &str) -> Vec<String> {
    let split = split(text);
    let shown = split
        .pieces
        .iter()
        .flat_map(|piece| read(text, piece, &split.definitions).shown);
    shown.map(|shown| shown.text.into_owned()).collect()
}

/// The text before a formula and behind it.
fn sides() -> impl Strategy<Value = (String, String)> {
    let words = || prop::collection::vec(prop::sample::select(WORDS.to_vec()), 0..4);
    let prefix = prop::sample::select(PREFIXES.to_vec());
    let ending = prop::sample::select(vec!["\n", "\r\n"]);
    (words(), words(), prefix, ending).prop_map(|(before, behind, (first, later), ending)| {
        let lines = |text: &str| text.replace('\n', &format!("{ending}{later}"));
        let (before, behind) = (before.concat(), behind.concat());
        let before = [first, &lines(before.trim_start())].concat();
        (before, lines(behind.trim_end()))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn text_beside_a_formula_is_written_as_beside_an_image(
        (before, behind) in sides(),
        (formula, image) in prop::sample::select(FORMULAS.to_vec()),
        away in 0..4_usize,
        is_before: bool,
        new in prop::option::of(prop::sample::select(TYPED.to_vec())),
    ) {
        let edit = Edit { away, is_before, new };
        let text = |own: &str| [&*before, OBJECT, &behind].concat().replace(OBJECT, own);
        // Two right beside each other can be one formula.
        let is_same = characters(&text(formula)) == characters(&text(image));
        let made = |own: &str| edit.of(&text(own), before.replace(OBJECT, own).len());
        if is_same && let (Some(with_formula), Some(with_image)) = (made(formula), made(image)) {
            // Only the signs of a formula can be others.
            prop_assert_eq!(own_signs(&with_formula, formula), with_image.replace(image, formula),
                "{:?} in {:?}, {:?}", edit, before, behind);
        }
    }
}
