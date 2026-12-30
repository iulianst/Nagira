//! Random keys in an open formula: they change only it, and undo gives every byte back.

use nagira_core::newline::LineEnding;
use proptest::prelude::*;
use rune::{Key, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::tests::{open_at, page, text};
use super::super::whole_tests::{check, steps};
use super::FormulaPlace;
use crate::State;
use crate::document::undo::Way;
use crate::tests::helpers::{primary, settle};

/// What can be around a formula: before it, behind it, and whether it is of more lines.
const AROUND: &[(&str, &str, bool)] = &[
    ("a ", " b", false),
    ("", "", false),
    ("**", "** b", false),
    ("a `c` ", " ` b", false),
    ("[a ", " b](u) $", false),
    ("5 \\$ ", " $5", false),
    ("# ", "\n\nb", false),
    ("- a\n  - ", " c\n- b", false),
    ("> a\r\n> ", "\r\n> b\r\n", false),
    ("| a | b |\n|---|---|\n| c ", " | d |\n", false),
    ("", " - b", false),
    ("> ", "> b", false),
    ("", "# b", false),
    ("- ", "[ ] a", false),
    ("a\\\\ ", "\\\n~~b~~", false),
    ("a\n\n", "\n\nb\n", true),
    ("a\r\n", "\r\nb\r\n", true),
    ("> ", "\n> b", true),
    ("- a\n\n  ", "\n\n  b\n", true),
];

const TEX: &[&str] = &["x", "\\frac{a}{b}", "x^2 + y", "\\text{a}", "\\$", "{}"];

#[derive(Clone, Debug)]
enum Act {
    Type(&'static str),
    Press(Key, bool),
    Paste(&'static str),
    SelectAll,
    Undo,
    Redo,
}

fn act() -> impl Strategy<Value = Act> {
    let typed = [
        "a", "1", " ", "\\", "$", "`", "|", "{", "}", "%", "-", "+", ">", "#", "=", "*", "_", "é",
        "~", "<", ",",
    ];
    let pasted = [
        "$a$",
        "$$\nb\n$$",
        "a\nb",
        "\n",
        "\n\n",
        "\\",
        "`$",
        "- a",
        "```",
        "$$",
        " ",
        "a % c\nb",
        "\r\n> a",
    ];
    let edits = [Key::Backspace, Key::Delete, Key::Enter];
    let moves = [
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Up,
        Key::Down,
    ];
    prop_oneof![
        8 => prop::sample::select(typed.to_vec()).prop_map(Act::Type),
        4 => prop::sample::select(edits.to_vec()).prop_map(|key| Act::Press(key, false)),
        3 => (prop::sample::select(moves.to_vec()), any::<bool>())
            .prop_map(|(key, shift)| Act::Press(key, shift)),
        2 => prop::sample::select(pasted.to_vec()).prop_map(Act::Paste),
        1 => Just(Act::SelectAll),
        1 => Just(Act::Undo),
        1 => Just(Act::Redo),
    ]
}

/// A document, and a place in its formula.
fn source() -> impl Strategy<Value = (String, u32)> {
    let around = prop::sample::select(AROUND.to_vec());
    let block = prop::sample::select(vec![("$$\n", "\n$$"), ("```math\n", "\n```")]);
    let line = prop::sample::select(vec![("$", "$"), ("$$", "$$"), ("$`", "`$")]);
    let tex = prop::sample::select(TEX.to_vec());
    (around, block, line, tex).prop_map(|((before, behind, has_lines), block, line, tex)| {
        let (open, close) = if has_lines { block } else { line };
        let last = before.rsplit('\n').next().unwrap_or_default();
        let prefix = if last.starts_with("- ") { "  " } else { last };
        let ending = if before.contains('\r') { "\r\n" } else { "\n" };
        let within = |text: &str| text.replace('\n', &format!("{ending}{prefix}"));
        let start = [before, &within(open)].concat();
        let at = start.len() as u32;
        ([&start, tex, &within(close), behind].concat(), at + 1)
    })
}

/// What is before the open formula and behind it, and its TeX. `None` while it is gone.
fn parts(rt: &Runtime<State>) -> Option<(String, String, String)> {
    let page = page(rt);
    let open = page.open.as_ref().filter(|open| open.gone.is_none())?;
    let text = text(rt);
    page.on_formula(text, LineEnding::Lf, open.place, |spot| {
        let range = spot.range();
        let (start, end) = (range.start as usize, range.end as usize);
        let outside = |part: &str| {
            let mut part = part.to_owned();
            // The fences of a `math` block get longer if its code has some too.
            while spot.signs().is_none() && part.contains("````") {
                part = part.replace("````", "```");
            }
            part
        };
        (
            outside(&text[..start]),
            outside(&text[end..]),
            spot.tex().to_owned(),
        )
    })
}

fn open_place(rt: &Runtime<State>) -> Option<FormulaPlace> {
    page(rt).open.as_ref().map(|open| open.place)
}

fn check_acts(source: &str, at: u32, acts: &[Act]) -> Result<(), TestCaseError> {
    let mut rt = open_at(source, at);
    rt.update(|s, _| {
        s.on_page(|page, doc| page.open_at_caret(doc.text()));
    });
    settle(&mut rt);
    prop_assume!(open_place(&rt).is_some());
    let first = parts(&rt).expect("the open formula");
    let mut before = text(&rt).to_owned();
    for act in acts {
        match act {
            Act::Type(typed) => press(&mut rt, Key::Text((*typed).to_owned())),
            Act::Press(key, true) => press_with(&mut rt, key.clone(), shift()),
            Act::Press(key, false) => press(&mut rt, key.clone()),
            Act::Paste(pasted) => rt.paste(*pasted),
            Act::SelectAll => rt.key(primary('a')),
            Act::Undo => rt.key(primary('z')),
            Act::Redo => rt.key(primary('y')),
        }
        settle(&mut rt);
        let what = || format!("{act:?} in {before:?} gave {:?}", text(&rt));
        check(&rt).map_err(|problem| TestCaseError::fail(format!("{}: {problem}", what())))?;
        let Some(open) = &page(&rt).open else {
            if !matches!(act, Act::Undo | Act::Redo) {
                prop_assert_eq!(text(&rt), &before, "{} and closed it", what());
            }
            break;
        };
        prop_assert!(open.edit.focused, "{}", what());
        prop_assert_eq!(&open.edit.text, &open.seen, "{}", what());
        if let Some((start, end, tex)) = parts(&rt) {
            prop_assert_eq!(&start, &first.0, "{}", what());
            prop_assert_eq!(&end, &first.1, "{}", what());
            prop_assert_eq!(&tex, &open.written, "{}", what());
        } else {
            prop_assert!(open.gone.is_some(), "{}", what());
            prop_assert_eq!(&open.written, "", "{}", what());
        }
        text(&rt).clone_into(&mut before);
    }
    rt.update(|s, _| {
        s.on_page(|page, _| page.drop_waiting());
    });
    // What was typed after an undo has no way on.
    while steps(&rt, Way::Redo) > 0 {
        rt.key(primary('y'));
        settle(&mut rt);
    }
    let last = text(&rt).to_owned();
    let count = steps(&rt, Way::Undo);
    for _ in 0..count {
        rt.key(primary('z'));
        settle(&mut rt);
        check(&rt)?;
    }
    prop_assert_eq!(text(&rt), source);
    for _ in 0..count {
        rt.key(primary('y'));
        settle(&mut rt);
        check(&rt)?;
    }
    prop_assert_eq!(text(&rt), last);
    Ok(())
}

/// What a pasted text is made of.
#[cfg(feature = "math")]
const PASTED: &[&str] = &[
    "%",
    "%",
    "% c\n",
    "%20",
    "%\n",
    "\n",
    "\n  ",
    " ",
    "\\",
    "\\\\",
    "\\%",
    "{",
    "}",
    "{",
    "}",
    "[",
    "]",
    "a",
    "b",
    "\\alpha",
    "\\ ",
    "\\frac",
    "\\frac{a}{b}",
    "\\sqrt",
    "\\text{",
    "\\text",
    "\\color{red}",
    "\\color",
    "\\url",
    "\\url{",
    "\\href{",
    "\\href",
    "\\verb",
    "\\verb|",
    "|",
    "\\path{",
    "\\includegraphics",
    "\\ce{",
    "\\def\\a",
    "\\operatorname",
    "*",
    "^",
    "_",
    "'",
    "\\left(",
    "\\right)",
    "\\begin{matrix}",
    "\\end{matrix}",
    "&",
    "\\hspace{1",
    "em",
    "\\tag{",
    "$",
];

#[cfg(feature = "math")]
fn pasted(most: usize) -> impl Strategy<Value = String> {
    let pieces = prop::collection::vec(prop::sample::select(PASTED), 0..most);
    pieces.prop_map(|pieces| pieces.concat())
}

#[cfg(feature = "math")]
proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn a_paste_in_one_line_draws_the_same(
        (before, new, behind) in (pasted(4), pasted(9), pasted(4)),
    ) {
        use crate::math::pixels;
        let line = super::typing::as_one_line(&new, [&before, &behind]);
        if let Some(line) = line.filter(|_| super::typing::next_comment(&new).is_some()) {
            prop_assert!(!line.contains('\n'));
            // A comment at the end of it goes no further.
            let last = new.rsplit('\n').next().unwrap_or_default();
            let end = super::typing::next_comment(last).map_or("", |_| "\n");
            let whole = pixels(&format!("{before}{new}{end}{behind}"));
            prop_assert!(whole == pixels(&format!("{before}{line}{behind}")), "{line:?}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn keys_in_a_formula_change_only_it(
        (source, at) in source(),
        acts in prop::collection::vec(act(), 1..24),
    ) {
        check_acts(&source, at, &acts)?;
    }
}
