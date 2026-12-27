//! Documents of formatted words for tests of the commands, and what their blocks show.

use nagira_markdown::edit::{IMAGE, Reading};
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

/// The text of a paragraph.
pub fn paragraph() -> impl Strategy<Value = String> {
    let word = prop::sample::select(WORDS.to_vec());
    let gap = prop::sample::select(GAPS.to_vec());
    prop::collection::vec((word, gap), 1..5).prop_map(|words| {
        let words: String = words.iter().flat_map(|(word, gap)| [*word, *gap]).collect();
        words.trim().to_owned()
    })
}

/// Paragraphs and headings of formatted words.
pub fn words() -> impl Strategy<Value = String> {
    let block = (prop::sample::select(PREFIXES.to_vec()), paragraph());
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    let blocks = prop::collection::vec(block, 1..4);
    (blocks, ending).prop_map(|(blocks, ending)| {
        let blocks: Vec<String> = blocks
            .into_iter()
            .map(|((first, rest), words)| {
                let between = if first == "# " {
                    " ".to_owned()
                } else {
                    format!("\n{rest}")
                };
                format!("{first}{}", words.replace('\n', &between))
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

/// Checks that each character is written as it was: what it looks like is the same for `&amp;` and `&`, and for a line
/// break and a space. One that became code or is code no more can be written in another way.
pub fn same_source(was: (&str, &Reading<'_>), is: (&str, &Reading<'_>)) -> Result<(), String> {
    for (old, new) in was.1.shown.iter().zip(&is.1.shown) {
        let (old_source, new_source) = (&was.0[old.range.clone()], &is.0[new.range.clone()]);
        // The signs of a formula can be other ones, with a space behind each backtick.
        let is_formula = old.text == IMAGE && old_source.starts_with('$');
        let tex = |source: &str| source.trim_matches(['$', '`', ' ']).to_owned();
        if is_formula && tex(old_source) == tex(new_source) {
            continue;
        }
        if old.code.is_some() == new.code.is_some() && old_source != new_source {
            return Err(format!("{old_source:?} is written as {new_source:?}"));
        }
    }
    Ok(())
}

/// The place in `text` that `at` stands for: on a character and not inside a CRLF.
pub fn place(text: &str, at: usize) -> u32 {
    let mut at = at % (text.len() + 1);
    while !text.is_char_boundary(at) || nagira_core::replacement::is_inside_crlf(text, at) {
        at -= 1;
    }
    at as u32
}
