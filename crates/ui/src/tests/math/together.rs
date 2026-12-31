//! Formulas with all that is around them: text, formats, tables, the modes and the history.

use nagira_core::newline::LineEnding;
use proptest::prelude::*;
use rune::{Key, KeyEvent, Mods};

use super::*;
use crate::page::tests::{click_at, page as edit_page, state, text};
use crate::page::whole_tests::check;

/// What a document is made of, each in blocks of its own.
const BLOCKS: &[&str] = &[
    "a $x^2$ b",
    "$x$",
    "**$y$** and $\\frac{a}{b}$c",
    "a $x$ $y$ b\\\\",
    "$$\nx+1\n$$",
    "a $$z$$ b",
    "```math\n\\frac{a}{b}\n```",
    "| $a$ | b |\n|---|---|\n| c | $x\\|y$ |",
    "> a $x$\n> $$\n> y\n> $$",
    "- $x$ a\n- b\n\n  $$\n  y\n  $$",
    "# a $x$",
    "text `code` $5 C:\\\\new",
    "[a $x$](u) $\\begin{matrix}a&b\\end{matrix}$",
    "",
];

#[derive(Clone, Debug)]
enum Act {
    /// A click on this one of the pictures.
    Open(usize),
    Click(f32, f32),
    Type(&'static str),
    Press(Key, bool),
    Paste(&'static str),
    Undo,
    Redo,
    /// To another mode and back.
    Leave(Mode),
    Theme(bool),
    Rest,
}

fn act() -> impl Strategy<Value = Act> {
    let typed = [
        "a", "b", "1", " ", "\\", "\\", "$", "$", "/", "^", "_", "%", "{", "}", "|", "`", "-", "*",
    ];
    let keys = [
        Key::Backspace,
        Key::Backspace,
        Key::Delete,
        Key::Enter,
        Key::Escape,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
        Key::Tab,
    ];
    let pasted = ["$a$", "a % c", "a % c\nb", "\\alpha", "x\n\ny", "$$\nb\n$$"];
    prop_oneof![
        3 => (0..8_usize).prop_map(Act::Open),
        1 => (260.0..890.0_f32, 70.0..500.0_f32).prop_map(|(x, y)| Act::Click(x, y)),
        8 => prop::sample::select(typed.to_vec()).prop_map(Act::Type),
        6 => (prop::sample::select(keys.to_vec()), prop::bool::weighted(0.2))
            .prop_map(|(key, shift)| Act::Press(key, shift)),
        1 => prop::sample::select(pasted.to_vec()).prop_map(Act::Paste),
        1 => Just(Act::Undo),
        1 => Just(Act::Redo),
        1 => prop::sample::select(vec![Mode::Source, Mode::Read]).prop_map(Act::Leave),
        1 => any::<bool>().prop_map(Act::Theme),
        2 => Just(Act::Rest),
    ]
}

fn go(page: &mut Page, act: &Act) {
    match act {
        Act::Open(index) => {
            let pictures = page.pictures();
            if !pictures.is_empty() {
                let (x, y) = centre(pictures[index % pictures.len()]);
                click_at(&mut page.rt, x, y);
            }
        }
        Act::Click(x, y) => click_at(&mut page.rt, *x, *y),
        Act::Type(typed) => page.rt.key(KeyEvent {
            key: Key::Text((*typed).to_owned()),
            mods: Mods::default(),
        }),
        // It takes the keyboard from the page then, and the app has the keys for the window.
        Act::Press(Key::Escape, _) if !edit_page(&page.rt).is_in_open() => {}
        Act::Press(key, shift) => page.rt.key(KeyEvent {
            key: key.clone(),
            mods: Mods {
                shift: *shift,
                ..Mods::default()
            },
        }),
        Act::Paste(pasted) => page.rt.paste(*pasted),
        Act::Undo => page.rt.key(primary('z')),
        Act::Redo => page.rt.key(primary('y')),
        Act::Leave(mode) => {
            page.show(*mode);
            page.show(Mode::Edit);
        }
        Act::Theme(is_dark) => page.rt.set_system_dark(*is_dark),
        Act::Rest => page.rest(),
    }
    page.poll();
    settle(&mut page.rt);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn formulas_and_all_around_them_are_undone(
        blocks in prop::collection::vec(prop::sample::select(BLOCKS), 1..5),
        ending in prop::sample::select(vec![LineEnding::Lf, LineEnding::Crlf]),
        acts in prop::collection::vec(act(), 1..30),
    ) {
        let source = blocks.join("\n\n") + "\n";
        let source = nagira_core::newline::normalize(&source, ending);
        let mut page = window(state(&source, 0));
        page.rest();
        for act in &acts {
            let before = text(&page.rt).to_owned();
            go(&mut page, act);
            let what = || format!("{act:?} in {before:?} gave {:?}", text(&page.rt));
            check(&page.rt)
                .map_err(|problem| TestCaseError::fail(format!("{}: {problem}", what())))?;
            if matches!(act, Act::Open(_) | Act::Click(..) | Act::Leave(_) | Act::Theme(_) | Act::Rest) {
                prop_assert_eq!(text(&page.rt), &before, "{}", what());
            }
        }
        page.rest();
        let last = text(&page.rt).to_owned();
        // What waits goes first.
        let count = 2 * acts.len() + 2;
        for _ in 0..count {
            page.rt.key(primary('z'));
            settle(&mut page.rt);
        }
        prop_assert_eq!(text(&page.rt), &source);
        for _ in 0..count {
            page.rt.key(primary('y'));
            settle(&mut page.rt);
        }
        // What was typed after an undo has no way on.
        if !acts.iter().any(|act| matches!(act, Act::Undo | Act::Redo)) {
            prop_assert_eq!(text(&page.rt), &last);
        }
    }
}
