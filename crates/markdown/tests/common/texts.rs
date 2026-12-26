//! New texts for the parts of a flowchart, made of all that is hard to write.

use proptest::prelude::*;
use proptest::sample::select;

/// What a text is made of.
const PIECES: [&str; 46] = [
    "a",
    "One",
    "two words",
    "end",
    "o",
    "x",
    "1",
    "é",
    "日本",
    " ",
    " ",
    "\n",
    "\\",
    "\\n",
    "\"",
    "#",
    ";",
    "#quot;",
    "#92;",
    "&",
    "&amp;",
    "&lt",
    "<",
    "<br>",
    ">",
    "[",
    "]",
    "(",
    ")",
    "{",
    "}",
    "|",
    "/",
    "-",
    "--",
    "-->",
    ".",
    "=",
    "~",
    "%",
    "%%",
    ":",
    "'",
    "@{",
    "+",
    ",",
];

/// The same with what cannot be written everywhere.
const ODD_PIECES: [&str; 12] = [
    "`",
    "$$",
    "$",
    "%%{",
    "}%%",
    "direction ",
    "LR",
    "style",
    "classDef",
    "\t",
    "\u{2028}",
    "\u{0}",
];

/// A text that a user could type or paste.
pub fn text() -> impl Strategy<Value = String> {
    let usual = select(&PIECES[..]);
    let odd = prop_oneof![5 => select(&PIECES[..]), 2 => select(&ODD_PIECES[..])];
    let joined = |pieces: Vec<&str>| pieces.concat();
    prop_oneof![
        4 => prop::collection::vec(usual, 0..6).prop_map(joined),
        1 => prop::collection::vec(odd, 0..6).prop_map(joined),
    ]
}
