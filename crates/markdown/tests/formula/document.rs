//! Documents with formulas in every kind of block, and hard TeX.

use proptest::prelude::*;

/// Formulas as they are written.
const FORMULAS: [&str; 14] = [
    "$x$",
    "$a + b$",
    "$`x`$",
    "$` a `$",
    "$``a`b``$",
    "$$x$$",
    "$$\nx\n$$",
    "$$\nx\ny + 1\n$$",
    "$$x\n  y$$",
    "$a\nb$",
    "$`a\nb`$",
    "$x \\| y$",
    "$\\frac{é}{b}$",
    "$x*y$",
];
/// What stands beside them.
const WORDS: [&str; 34] = [
    "a",
    "b c",
    "é",
    " ",
    " ",
    " ",
    " ",
    "\n",
    "(",
    ")",
    "*",
    "**",
    "**b**",
    "[a](u)",
    "[a]",
    "`c`",
    "`",
    "$5 ",
    " 6$",
    "<b>",
    "\\",
    "\"",
    ": ",
    "&amp;",
    "!",
    "  \n",
    "[$x$]",
    "[$x$][]",
    "[a $x$]",
    "[b $x$][$x$]",
    "[$x$][a $x$]",
    "[*b* $x$](u)",
    "[a [$x$]](u)",
    "[[$x$]][a]",
];
/// What the first line of a block starts with, and the later ones.
const PREFIXES: [(&str, &str); 22] = [
    ("", ""),
    ("", ""),
    ("", ""),
    ("# ", ""),
    ("> ", "> "),
    (">", ">"),
    ("> ", ""),
    ("- ", "  "),
    ("- ", ""),
    ("12) ", "    "),
    ("- [ ] ", "  "),
    ("> 1. ", ">    "),
    ("- > ", "  > "),
    ("   - ", "     "),
    ("[b]: u\n    ", ""),
    ("[b]: u\n", ""),
    ("[b]: u\n[c]: v\n  't'\n    ", ""),
    ("<b>\n", ""),
    ("<!-- ` -->\n", ""),
    ("> <b>\n> ", "> "),
    ("- [b]: u\n      ", "  "),
    ("```\n`\n```\n", ""),
];
/// Parts of TeX, with the starts of blocks at the starts of lines.
const TEX: [&str; 40] = [
    "x",
    "y",
    "+b",
    "\\frac{a}{b}",
    "\\text{$x$}",
    "\\alpha",
    " ",
    " ",
    "\n",
    "\n",
    "\n\n",
    "\\",
    "\\\\",
    "$",
    "$$",
    "`",
    "``",
    "%",
    "% c",
    "|",
    "\\|",
    "[",
    "](",
    ")",
    "*",
    "_",
    "<",
    "<b",
    ">",
    "&",
    "\n- a",
    "\n+",
    "\n1. c",
    "\n#",
    "\n=",
    "\n---",
    "\n```",
    "\n<div>",
    "\n    f",
    "é",
];

fn piece() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::sample::select(FORMULAS.to_vec()),
        prop::sample::select(WORDS.to_vec()),
        prop::sample::select(WORDS.to_vec()),
    ]
    .prop_map(str::to_owned)
}

/// A block with formulas in it.
fn block() -> impl Strategy<Value = String> {
    let words = || prop::collection::vec(piece(), 0..4);
    let text = (words(), prop::sample::select(FORMULAS.to_vec()), words()).prop_map(
        |(before, formula, after)| [before.concat(), formula.to_owned(), after.concat()].concat(),
    );
    let kind = 0..8_usize;
    (text, kind, prop::sample::select(PREFIXES.to_vec())).prop_map(
        |(text, kind, (first, later))| {
            let text = match kind {
                0 => {
                    let cell = text.replace('\n', " ").replace('|', "\\|");
                    format!("| a | {cell} |\n|---|---|\n| {cell} |\n| b | {cell} |")
                }
                1 => format!("```math\n{}\n```", text.replace(['$', '`'], "")),
                2 => format!("~~~ math\n{}\n~~~", text.replace("$$", "")),
                _ if first == "# " => text.replace('\n', " "),
                _ => text.trim_matches([' ', '\n']).to_owned(),
            };
            first.to_owned() + &text.replace('\n', &format!("\n{later}"))
        },
    )
}

/// A few blocks.
pub fn document() -> impl Strategy<Value = String> {
    let blocks = prop::collection::vec(block(), 1..4);
    let gap = prop::sample::select(vec!["\n\n", "\n\n", "\n"]);
    let end = prop::sample::select(vec!["", "\n", "\n\n[a]: u\n[$x$]: u\n[a $x$]: u\n"]);
    let ending = prop::sample::select(vec!["\n", "\n", "\r\n", "\r"]);
    (blocks, gap, end, ending)
        .prop_map(|(blocks, gap, end, ending)| (blocks.join(gap) + end).replace('\n', ending))
}

/// A change of TeX: what goes, given as shares of it, and what comes.
pub type Change = (f64, usize, String);

pub fn changes(count: usize) -> impl Strategy<Value = Vec<Change>> {
    let gone = prop_oneof![Just(0), Just(0), 0_usize..4, Just(1_000)];
    let new = prop::collection::vec(prop::sample::select(TEX.to_vec()), 0..3);
    prop::collection::vec(
        (0.0..=1.0, gone, new.prop_map(|parts| parts.concat())),
        1..=count,
    )
}

/// `tex` with `change`, and where the caret is then.
pub fn changed(tex: &str, (at, gone, new): &Change) -> (String, usize) {
    let mut places: Vec<usize> = tex.char_indices().map(|(at, _)| at).collect();
    places.push(tex.len());
    let first = ((places.len() - 1) as f64 * at) as usize;
    let last = (first + gone).min(places.len() - 1);
    let (start, end) = (places[first], places[last]);
    (
        [&tex[..start], new, &tex[end..]].concat(),
        start + new.len(),
    )
}
