//! Documents of formatted words for tests of the commands, and what their blocks show.

use nagira_markdown::edit::Reading;
use nagira_markdown::{Piece, PieceKind};
use proptest::prelude::*;

const WORDS: [&str; 38] = [
    "a",
    "b c",
    "*x*",
    "**x y**",
    "_x_",
    "__x y__",
    "~~x y~~",
    "~x~",
    "`x y`",
    "` `",
    "[x y](u)",
    "[*x* y](u)",
    "***x y***",
    "**a *b***",
    "*a **b** c*",
    "**[x](u)**",
    "**`x`**",
    "\"x\"",
    "*\"x\"*",
    "\\*",
    "&amp;",
    "![d](u)",
    "[x]",
    "<b>",
    "<https://a.b>",
    "1.",
    "é",
    "$x$",
    "$$x$$",
    "$`x`$",
    "**$x$**",
    "$5",
    "[$x$]",
    "[a $x$][]",
    "[*c* $x$]",
    "[b $`y`$][$x$]",
    "[a [$x$]](u)",
    "[[$x$]][x]",
];
const GAPS: [&str; 9] = [" ", " ", " ", "", "", ".", "\n", "  \n", "\\\n"];
const PREFIXES: [(&str, &str); 7] = [
    ("", ""),
    ("# ", ""),
    ("> ", "> "),
    ("- ", "  "),
    ("> 1. ", ">    "),
    ("- [ ] ", "  "),
    ("> 1. [x] ", ">    "),
];

/// Paragraphs and headings of formatted words.
pub fn words() -> impl Strategy<Value = String> {
    let word = prop::sample::select(WORDS.to_vec());
    let gap = prop::sample::select(GAPS.to_vec());
    let block = (
        prop::sample::select(PREFIXES.to_vec()),
        prop::collection::vec((word, gap), 1..5),
    );
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    let blocks = prop::collection::vec(block, 1..4);
    (blocks, ending).prop_map(|(blocks, ending)| {
        let blocks: Vec<String> = blocks
            .into_iter()
            .map(|((first, rest), words)| {
                let words: String = words.iter().flat_map(|(word, gap)| [*word, *gap]).collect();
                let between = if first == "# " {
                    " ".to_owned()
                } else {
                    format!("\n{rest}")
                };
                format!("{first}{}", words.trim().replace('\n', &between))
            })
            .collect();
        (blocks.join("\n\n") + "\n\n[x]: u\n[$x$]: u\n[a $x$]: u\n[*c* $x$]: u\n")
            .replace('\n', ending)
    })
}

pub fn is_words(piece: &Piece) -> bool {
    matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_))
}

/// A character, and whether it has bold, italic, struck, code and link.
pub type Look = (String, [bool; 5]);

/// What each character looks like.
pub fn looks(reading: &Reading<'_>) -> Vec<Look> {
    let shown = reading.shown.iter();
    shown
        .map(|shown| {
            let [strong, emphasis, struck] = shown.formats;
            let marks = [strong, emphasis, struck, shown.code, shown.link];
            (shown.text.to_string(), marks.map(|marks| marks.is_some()))
        })
        .collect()
}

/// The place in `text` that `at` stands for: on a character and not inside a CRLF.
pub fn place(text: &str, at: usize) -> u32 {
    let mut at = at % (text.len() + 1);
    while !text.is_char_boundary(at) || nagira_core::replacement::is_inside_crlf(text, at) {
        at -= 1;
    }
    at as u32
}
