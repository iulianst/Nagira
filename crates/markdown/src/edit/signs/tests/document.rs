//! Random documents with a place for a formula, and random TeX for it.

use proptest::prelude::*;

/// What stands beside the formula: all that can pair with something in it, or make it something else.
const WORDS: [&str; 47] = [
    "$5 ",
    " 6$",
    "($)",
    "a",
    "b c",
    "é",
    "5",
    " ",
    " ",
    " ",
    "\n",
    "\n",
    "`",
    "``",
    "`c`",
    "$",
    "$$",
    "$x$",
    "$`y`$",
    "$$z$$",
    "*",
    "**",
    "_",
    "~~",
    "[",
    "](u)",
    "]",
    "[a]",
    "[a]:",
    "![",
    "(",
    ")",
    "<",
    "<b ",
    ">",
    "<b>",
    "\\",
    "\"",
    "|",
    ":",
    "&amp;",
    "%",
    "http://a.b",
    "- ",
    "#",
    "=",
    "  \n",
];
/// Parts of TeX, with the starts of blocks at the starts of lines.
const TEX: [&str; 45] = [
    "x",
    "a",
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
    "\n+ b",
    "\n1. c",
    "\n2. d",
    "\n3)",
    "\n#",
    "\n# e",
    "\n=",
    "\n---",
    "\n***",
    "\n```",
    "\n<div>",
    "\n    f",
    "\u{a0}",
    "\0",
];
/// What the first line of a level starts with, and the later ones.
const LEVELS: [(&str, &str); 12] = [
    ("> ", "> "),
    (">", ">"),
    ("> ", ""),
    ("- ", "  "),
    ("- ", ""),
    ("* ", "  "),
    ("-   ", "    "),
    ("1. ", "   "),
    ("2. ", "   "),
    ("12) ", "    "),
    ("- [ ] ", "  "),
    ("   - ", "     "),
];
/// Blocks beside the one with the formula.
const BLOCKS: [&str; 16] = [
    "a",
    "# h",
    "a\n---",
    "***",
    "[a]: x",
    "[a]: <x>\n[b]: y 't'",
    "```\na\n```",
    "```\na",
    "    code",
    "<div>\na\n</div>",
    "<!-- a",
    "| a |\n|---|\n| b |",
    "- c",
    "> d",
    "2. e",
    "",
];

/// A document with `¦` where the formula goes.
pub fn document() -> impl Strategy<Value = String> {
    let line = prop::collection::vec(prop::sample::select(WORDS.to_vec()), 0..4);
    let heading = prop::sample::select(vec![
        ("", ""),
        ("", ""),
        ("", ""),
        ("# ", ""),
        ("", "\n==="),
    ]);
    let block = (heading, line.clone(), line).prop_map(|((start, end), before, after)| {
        [start, &before.concat(), "¦", &after.concat(), end].concat()
    });
    let beside = || {
        let gap = prop::sample::select(vec!["\n", "\n\n", "\n\n", "\n\n\n"]);
        (prop::sample::select(BLOCKS.to_vec()), gap)
    };
    let levels = prop::collection::vec(prop::sample::select(LEVELS.to_vec()), 0..3);
    // The levels of the block above, which the one with the formula can go on in.
    let start = prop::sample::select(vec!["", "", "", "---\n", "---\nk: v\n---\n", "+++\n"]);
    let ending = prop::sample::select(vec!["\n", "\n", "\r\n", "\r"]);
    let parts = (
        start,
        beside(),
        block,
        beside(),
        levels,
        any::<bool>(),
        ending,
    );
    parts.prop_map(|(start, above, block, below, levels, is_first, ending)| {
        let own = if is_first {
            [&block, below.1, below.0].concat()
        } else {
            [above.0, above.1, &block, below.1, below.0].concat()
        };
        let mut text = own;
        for (first, later) in levels.into_iter().rev() {
            text = first.to_owned() + &text.replace('\n', &format!("\n{later}"));
        }
        if is_first {
            text = [above.0, above.1, &text].concat();
        }
        (start.to_owned() + &text).replace('\n', ending)
    })
}

/// TeX, most of it broken.
pub fn tex() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(TEX.to_vec()), 1..6).prop_map(|parts| parts.concat())
}
