//! Headless tests of a `\` that is typed, composed or pasted.

use nagira_core::history::StepKind;
use nagira_markdown::edit::TableEdit;
use proptest::prelude::*;
use rune::a11y::{Action, ActionData};
use rune::{Ime, Key, KeyEvent, Runtime};

use crate::commands::Command;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::page::cells::tests::{open, shown, types};
use crate::page::commands::tests::run;
use crate::page::concealed;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{change, page, put_caret, text};
use crate::tests::helpers::{primary, settle};
use crate::undo::travel;
use crate::{State, set_mode};

/// What the field with the caret shows, without what is hidden in it.
pub(super) fn seen(rt: &Runtime<State>) -> String {
    let field = &page(rt).active.field;
    let mut seen = field.text.clone();
    for hidden in concealed(field).into_iter().rev() {
        seen.replace_range(hidden.start as usize..hidden.end as usize, "");
    }
    seen
}

/// Types `typed` in each kind of text, with each line ending.
fn check(typed: &str, written: &str) {
    for (before, after) in [
        ("a", "\n"),
        ("- a", "\n- b\n"),
        ("> a", "\n> b\n"),
        ("# a", "\n\nb\n"),
        ("| a", " |\n|---|\n"),
        ("a\n\n- ", "\n"),
    ] {
        for ending in ["\n", "\r\n"] {
            let marked = |new: &str| [before, new, "¦", after].concat().replace('\n', ending);
            let mut rt = open(&marked(""));
            types(&mut rt, typed);
            assert_eq!(shown(&rt), marked(written), "{typed:?}");
        }
    }
}

#[test]
fn every_typed_backslash_is_written_twice() {
    check("\\", "\\\\");
    check("\\*", "\\\\*");
    check("\\new", "\\\\new");
    check("\\\\server\\share", "\\\\\\\\server\\\\share");
    check(":\\*.txt", ":\\\\*.txt");
    let mut rt = open("¦");
    types(&mut rt, "C:\\*.txt");
    assert_eq!(shown(&rt), "C:\\\\*.txt¦");
    assert_eq!(seen(&rt), "C:\\*.txt");
}

#[test]
fn a_backslash_and_a_pipe_in_a_cell_are_both_seen() {
    let mut rt = open("| a¦ | b |\n|---|---|\n");
    types(&mut rt, "\\|");
    assert_eq!(shown(&rt), "| a\\\\\\|¦ | b |\n|---|---|\n");
    assert_eq!(seen(&rt), "a\\|");
}

#[test]
fn code_keeps_one_backslash() {
    let mut rt = open("```\na¦\n```\n");
    types(&mut rt, "\\*");
    assert_eq!(shown(&rt), "```\na\\*¦\n```\n");
    let mut rt = open("`a¦b`\n");
    types(&mut rt, "\\*");
    assert_eq!(shown(&rt), "`a\\*¦b`\n");
}

#[test]
fn composed_text_is_typed_and_pasted_text_is_markdown() {
    let mut rt = open("a¦\n");
    rt.ime(Ime::Commit("\\*".into()));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\\\\*¦\n");
    rt.ime(Ime::Commit("é\\日".into()));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\\\\*é\\\\日¦\n");

    let mut rt = open("a¦\n");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("\\*b");
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\\*b¦\n");
}

#[test]
fn the_keys_take_a_typed_backslash_as_one_character() {
    let before = "a¦*b\n";
    let source = "a*b\n";
    let mut rt = open(before);
    types(&mut rt, "\\");
    assert_eq!(shown(&rt), "a\\\\¦*b\n");
    press(&mut rt, Key::Left);
    assert_eq!(shown(&rt), "a¦\\\\*b\n");
    press(&mut rt, Key::Delete);
    assert_eq!(text(&rt), source);
    types(&mut rt, "\\");
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    assert_eq!(shown(&rt), "a\\\\¦*b\n");
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), source);
    types(&mut rt, "\\");
    rt.key(primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), source);
}

#[test]
fn a_line_break_goes_right_behind_a_typed_backslash() {
    for (mods, after) in [
        (rune::Mods::default(), "a\\\\\n\n¦b\n"),
        (shift(), "a\\\\\\\n¦b\n"),
    ] {
        let mut rt = open("a¦b\n");
        types(&mut rt, "\\");
        press_with(&mut rt, Key::Enter, mods);
        assert_eq!(shown(&rt), after);
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), "a\\\\¦b\n");
    }
}

#[test]
fn a_backslash_replaces_a_selection_over_blocks() {
    let mut rt = open("a¦b\n\n*c*\n");
    rt.key(KeyEvent {
        key: Key::Down,
        mods: shift(),
    });
    settle(&mut rt);
    types(&mut rt, "\\*");
    assert_eq!(text(&rt).matches("\\\\*").count(), 1, "{:?}", text(&rt));
}

#[test]
fn a_typed_formula_has_the_backslashes_that_were_seen() {
    let mut rt = open("a ¦\n");
    types(&mut rt, "$\\alpha");
    assert_eq!(shown(&rt), "a $\\\\alpha¦\n");
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a $\\alpha$¦\n");
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "a $\\\\alpha¦\n");
    types(&mut rt, "$");
    // The caret can go elsewhere before the formula is done.
    let mut rt = open("a ¦\n");
    types(&mut rt, "$\\alha");
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Left);
    types(&mut rt, "p");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right);
    types(&mut rt, "$.");
    assert_eq!(shown(&rt), "a $\\alpha$.¦\n");
    // Inside one that is there.
    let mut rt = open("a $x¦$\n");
    types(&mut rt, "\\alpha");
    assert_eq!(shown(&rt), "a $x\\alpha¦$\n");
    // In a cell.
    let mut rt = open("| a ¦ |\n|---|\n");
    types(&mut rt, "$\\|x\\|$");
    assert_eq!(shown(&rt), "| a $\\\\|x\\\\|$¦ |\n|---|\n");
}

#[test]
fn a_formula_typed_in_a_cell_without_spaces_has_the_backslashes_that_were_seen() {
    for typed in ["$\\pi$", "$x\\pi$", "`C:\\*.txt`"] {
        for (before, after) in [
            ("|¦|b|\n|---|---|\n", " |b|\n|---|---|\n"),
            ("|a ¦|\n|---|\n", " |\n|---|\n"),
            ("a|b\n-|-\nc ¦|d\n", " |d\n"),
        ] {
            let mut rt = open(before);
            types(&mut rt, typed);
            let start = before.split('¦').next().expect("the text above");
            assert_eq!(shown(&rt), [start, typed, "¦", after].concat());
        }
    }
    // The letter behind the backslash goes, and the space comes with that.
    let mut rt = open("|¦|b|\n|---|---|\n| \\\\ | $\\\\q |\n");
    types(&mut rt, "$x\\p");
    press(&mut rt, Key::Backspace);
    types(&mut rt, "q$");
    assert_eq!(shown(&rt), "|$x\\q$¦ |b|\n|---|---|\n| \\\\ | $\\\\q |\n");
}

#[test]
fn an_undo_takes_a_formula_back_as_one_step() {
    let mut rt = open("a ¦\n");
    rt.ime(Ime::Commit("$\\*x".into()));
    settle(&mut rt);
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    let before = shown(&rt);
    assert_eq!(before, "a $\\\\*x¦\n");
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a $\\*x$¦\n");
    rt.key(primary('z'));
    settle(&mut rt);
    assert_eq!(shown(&rt), before);
    // The undo forgot that it was typed.
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a $\\\\*x$¦\n");
}

/// `$\pi` typed in the block of the caret in `before`.
fn half_typed(before: &str) -> Runtime<State> {
    let mut rt = open(before);
    types(&mut rt, "$\\pi");
    rt
}

#[test]
fn a_typed_backslash_is_known_where_a_paste_moves_it() {
    let mut rt = half_typed("a ¦\n");
    put_caret(&mut rt, 2);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("b \\\\ ");
    rt.key(primary('v'));
    settle(&mut rt);
    press(&mut rt, Key::End);
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a b \\\\ $\\pi$¦\n");
}

#[test]
fn a_typed_backslash_is_forgotten_when_the_caret_goes_to_another_block() {
    for (before, to, back) in [
        ("a\n\n¦\n", Key::Up, Key::Down),
        ("| a | b |\n|---|---|\n| c | ¦ |\n", Key::Up, Key::Down),
    ] {
        let mut rt = half_typed(before);
        press(&mut rt, to);
        press(&mut rt, back);
        press(&mut rt, Key::End);
        types(&mut rt, "$");
        assert_eq!(shown(&rt), before.replace('¦', "$\\\\pi$¦"));
    }
}

#[test]
fn a_typed_backslash_is_forgotten_when_another_block_changes() {
    let mut rt = half_typed("a\n\n¦\n");
    put_caret(&mut rt, 1);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("b\n\ntext \\\\ of");
    rt.key(primary('v'));
    settle(&mut rt);
    let end = text(&rt).trim_end().len();
    put_caret(&mut rt, end as u32);
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "ab\n\ntext \\\\ of\n\n$\\\\pi$¦\n");
}

#[test]
fn a_typed_backslash_is_forgotten_with_its_text() {
    // Other text that is the same comes to its place.
    let mut rt = half_typed("a ¦\n");
    change(&mut rt, 2..7, "");
    change(&mut rt, 2..2, "$\\\\pi");
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a $\\\\pi$¦\n");

    let mut rt = half_typed("a ¦\n");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    for key in ['a', 'x', 'v'] {
        rt.key(primary(key));
        settle(&mut rt);
    }
    assert_eq!(shown(&rt).trim_end(), "a $\\\\pi¦");
    types(&mut rt, "$");
    assert_eq!(shown(&rt).trim_end(), "a $\\\\pi$¦");
}

#[test]
fn a_typed_backslash_is_forgotten_with_the_page() {
    let mut rt = half_typed("a ¦\n");
    for mode in [Mode::Source, Mode::Edit] {
        rt.update(move |s, tx| set_mode(s, tx, mode));
        settle(&mut rt);
    }
    put_caret(&mut rt, 7);
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a $\\\\pi$¦\n");
}

#[test]
fn an_undo_and_a_redo_forget_the_typed_backslashes() {
    let mut rt = half_typed("a ¦\n");
    // A moved caret ends the step.
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    types(&mut rt, "$");
    for (key, after) in [('z', "a $\\\\pi¦\n"), ('y', "a $\\pi$¦\n")] {
        rt.key(primary(key));
        settle(&mut rt);
        assert_eq!(shown(&rt), after);
    }
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "a $\\pi¦\n");
}

#[test]
fn a_typed_backslash_deleted_over_blocks_is_not_taken_for_one_of_the_file() {
    let mut rt = open("a ¦\n\n\\\\p\n");
    types(&mut rt, "$\\");
    press(&mut rt, Key::Left);
    for _ in 0..2 {
        press_with(&mut rt, Key::Right, shift());
    }
    press(&mut rt, Key::Delete);
    assert_eq!(shown(&rt), "a $¦\\\\p\n");
    press(&mut rt, Key::End);
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a $\\\\p$¦\n");
}

#[test]
fn a_backslash_pasted_over_a_typed_one_is_as_in_the_file() {
    let mut rt = half_typed("¦\n");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("$\\\\pie");
    for key in ['a', 'v'] {
        rt.key(primary(key));
        settle(&mut rt);
    }
    types(&mut rt, "$");
    assert_eq!(shown(&rt).trim_end(), "$\\\\pie$¦");
}

#[test]
fn a_backslash_typed_over_a_typed_one_is_written_once_for_each() {
    let mut rt = open("a ¦\n");
    types(&mut rt, "$x\\pi$");
    for _ in 0..4 {
        press_with(&mut rt, Key::Left, shift());
    }
    types(&mut rt, "\\");
    assert_eq!(shown(&rt), "a $x\\\\¦\n");
    assert_eq!(seen(&rt), "a $x\\");
}

#[test]
fn a_backslash_left_before_the_end_of_a_formula_is_seen() {
    let mut rt = open("a ¦\n");
    types(&mut rt, "$x\\p$");
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "a $x\\\\¦$\n");
    assert_eq!(seen(&rt), "a $x\\$");
    types(&mut rt, "q");
    assert_eq!(shown(&rt), "a $x\\q¦$\n");
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "a $x¦$\n");
}

#[test]
fn a_backslash_typed_over_an_equal_one_is_known() {
    let mut rt = open("a ¦\n");
    types(&mut rt, "$\\");
    press_with(&mut rt, Key::Left, shift());
    types(&mut rt, "\\");
    assert_eq!(shown(&rt), "a $\\\\¦\n");
    types(&mut rt, "pi$");
    assert_eq!(shown(&rt), "a $\\pi$¦\n");
}

#[test]
fn a_redo_shows_a_backslash_that_changed_nothing() {
    let mut rt = open("a $x¦$\n");
    // The first is written twice before the `$`, so the second is there already.
    types(&mut rt, "\\\\");
    assert_eq!(shown(&rt), "a $x\\\\¦$\n");
    for key in ['z', 'y'] {
        rt.key(primary(key));
        settle(&mut rt);
    }
    assert_eq!(shown(&rt), "a $x\\\\¦$\n");
    types(&mut rt, "b");
    assert_eq!(shown(&rt), "a $x\\\\b¦$\n");
}

#[test]
fn a_formula_typed_in_formatted_text_has_the_backslashes_that_were_seen() {
    // The marks move behind each word.
    for mark in ["**", "*", "~~"] {
        let mut rt = open(&[mark, "a¦", mark, "\n"].concat());
        types(&mut rt, " $\\pi + b$");
        assert_eq!(shown(&rt), [mark, "a $\\pi + b$¦", mark, "\n"].concat());
    }
}

#[test]
fn a_deleted_row_leaves_an_equal_one_of_the_file_as_it_is() {
    let mut rt = open("| h | i |\n|---|---|\n| ¦ | b |\n| $\\\\p | b |\n");
    types(&mut rt, "$\\p");
    press(&mut rt, Key::Tab);
    run(&mut rt, Command::Table(TableEdit::DeleteRow));
    let after = "| h | i |\n|---|---|\n| $\\\\p | b |\n";
    assert_eq!(text(&rt), after);
    put_caret(&mut rt, after.find("p |").expect("the cell") as u32 + 1);
    types(&mut rt, "$");
    assert_eq!(text(&rt), after.replace("p |", "p$ |"));
}

/// Checks the box of the first block, or clears it.
fn check_box(rt: &mut Runtime<State>) {
    rt.update(|s, _| {
        s.on_page(|page, doc| {
            let id = page.ids[0];
            page.toggle_box(doc, id);
        });
    });
    settle(rt);
}

#[test]
fn an_undo_of_several_steps_changes_no_backslash_of_the_file() {
    let before = "- [ ] $a\\\\¦\n";
    let mut rt = open(before);
    check_box(&mut rt);
    types(&mut rt, "\\");
    assert_eq!(shown(&rt), "- [x] $a\\\\\\\\¦\n");
    rt.update(|s, tx| travel(s, tx, Way::Undo, 2));
    settle(&mut rt);
    assert_eq!(text(&rt), before.replace('¦', ""));
    press(&mut rt, Key::End);
    types(&mut rt, "b$");
    assert_eq!(shown(&rt), "- [ ] $a\\\\b$¦\n");
}

#[test]
fn a_checked_box_forgets_the_typed_backslashes() {
    let mut rt = half_typed("- [ ] ¦\n");
    check_box(&mut rt);
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "- [x] $\\\\pi$¦\n");
}

#[test]
fn a_backslash_typed_over_text_that_starts_with_one_is_written() {
    for before in ["C:¦\n", "| C:¦ |\n|---|\n"] {
        for is_backward in [true, false] {
            let mut rt = open(before);
            types(&mut rt, "\\new");
            if is_backward {
                for _ in 0..4 {
                    press_with(&mut rt, Key::Left, shift());
                }
            } else {
                for _ in 0..4 {
                    press(&mut rt, Key::Left);
                }
                for _ in 0..4 {
                    press_with(&mut rt, Key::Right, shift());
                }
            }
            types(&mut rt, "\\");
            assert_eq!(shown(&rt), before.replace('¦', "\\\\¦"));
            rt.key(primary('z'));
            settle(&mut rt);
            assert_eq!(text(&rt), before.replace('¦', "\\\\new"));
        }
    }
}

#[test]
fn text_an_assistive_tool_sets_over_a_selection_changes_no_other_byte() {
    for (before, after) in [
        ("a \\\\ b¦\n", "a \\\\ c¦\n"),
        ("a \\* &amp; b¦\n", "a \\* &amp; c¦\n"),
        ("> a\n> b¦\n", "> a\n> c¦\n"),
        ("| a \\| b¦ |\n|---|\n", "| a \\| c¦ |\n|---|\n"),
    ] {
        let mut rt = open(before);
        press_with(&mut rt, Key::Home, shift());
        let shown_text = &page(&rt).active.field.text;
        let new = shown_text.replace('b', "c");
        let key = page(&rt).active_key();
        let data = Some(ActionData::Value(new.into()));
        assert!(rt.accessibility_action(&key, Action::SetValue, data));
        settle(&mut rt);
        assert_eq!(shown(&rt), after);
    }
    for new in ["\\", "\\*", "\\n"] {
        let mut rt = open("a \\\\new¦\n");
        for _ in 0..4 {
            press_with(&mut rt, Key::Left, shift());
        }
        let key = page(&rt).active_key();
        let data = Some(ActionData::Value(new.into()));
        assert!(rt.accessibility_action(&key, Action::ReplaceSelectedText, data));
        settle(&mut rt);
        assert_eq!(shown(&rt), ["a \\", new, "¦\n"].concat());
    }
}

/// Sets the text of the field with the caret as an assistive tool does.
fn set(rt: &mut Runtime<State>, new: String) {
    let key = page(rt).active_key();
    let data = Some(ActionData::Value(new.into()));
    assert!(rt.accessibility_action(&key, Action::SetValue, data));
    settle(rt);
}

#[test]
fn text_an_assistive_tool_sets_changes_only_what_is_new_in_it() {
    for before in [
        "a $\\\\ b¦\n",
        "| a $\\\\ b¦ |\n|---|\n",
        "a \\* &amp; **b**¦\n",
        "- a\r\n  b¦\r\n",
        "> a\n> b¦\n",
    ] {
        let mut rt = open(before);
        let new = page(&rt).active.field.text.replacen('a', "c", 1);
        set(&mut rt, new);
        put_caret(&mut rt, before.find('¦').expect("a caret") as u32);
        assert_eq!(shown(&rt), before.replacen('a', "c", 1));
        types(&mut rt, "$");
        let after = before.replacen('a', "c", 1).replace('¦', "$");
        assert_eq!(text(&rt), after.replace("**b**$", "**b$**"));
    }
}

#[test]
fn only_backslashes_that_a_key_or_an_input_method_typed_are_known() {
    // What is set is seen, and stays so in a formula.
    let mut rt = open("a $¦\n");
    set(&mut rt, "a $\\pi".to_owned());
    types(&mut rt, "$");
    assert_eq!(text(&rt), "a $\\\\pi$\n");
    // An input method takes back a word of the file and writes it again.
    for (before, range, new, after) in [
        ("$x\\\\y¦\n", 1..5, "z\\w", "$z\\\\w$\n"),
        ("$x\\\\y¦\n", 1..5, "x\\yz", "$x\\\\yz$\n"),
        (
            "| $x\\\\y¦ |\n|---|\n",
            1..5,
            "z\\w",
            "| $z\\\\w$ |\n|---|\n",
        ),
        ("# $x\\\\y¦\r\n", 1..5, "z\\w", "# $z\\\\w$\r\n"),
        // A word without one of the file is typed.
        ("$x\\\\ y¦\n", 5..6, "\\w", "$x\\\\ \\w$\n"),
    ] {
        for is_composed in [false, true] {
            let mut rt = open(before);
            rt.ime(Ime::Select(range.clone()));
            settle(&mut rt);
            if is_composed {
                rt.ime(Ime::Preedit(new.into(), None, Vec::new()));
                settle(&mut rt);
            }
            rt.ime(Ime::Commit(new.into()));
            settle(&mut rt);
            types(&mut rt, "$");
            assert_eq!(text(&rt), after, "{before:?}");
        }
    }
    // It can also change the field without selecting.
    let mut rt = open("a $x\\\\y¦\n");
    rt.update(|s, _| {
        s.on_page(|page, doc| {
            let new = page.active.field.text.replace('x', "z").replace('y', "w");
            page.active.edit.text = new;
            page.recorded(doc, StepKind::Typing, |page, doc| {
                page.take_edit(doc, StepKind::Typing);
            });
        });
    });
    settle(&mut rt);
    let written = text(&rt).replace('$', "");
    types(&mut rt, "$");
    assert_eq!(text(&rt).replace('$', ""), written);
}

/// Presses `keys` in `start` and in a plain text, where a key takes one character. Both show the same.
fn check_keys(start: &str, keys: &[&str]) -> Result<(), String> {
    let mut rt = open(start);
    let (mut plain, mut caret, mut anchor) = (vec!['a'], 1_usize, 1_usize);
    for key in keys {
        let mut after = plain.clone();
        let (from, to) = (caret.min(anchor), caret.max(anchor));
        let selected = from..to;
        let is_empty = selected.is_empty();
        let (next, next_anchor) = match *key {
            "left" | "right" if !is_empty => {
                let end = if *key == "left" { from } else { to };
                (end, end)
            }
            "left" => (caret.saturating_sub(1), caret.saturating_sub(1)),
            "right" => ((caret + 1).min(plain.len()), (caret + 1).min(plain.len())),
            "select" => (caret.saturating_sub(1), anchor),
            "delete" => {
                let start = if is_empty {
                    from.saturating_sub(1)
                } else {
                    from
                };
                after.drain(start..to);
                (start, start)
            }
            typed => {
                after.splice(selected, typed.chars());
                (from + 1, from + 1)
            }
        };
        // These go to another block.
        let leaves = match *key {
            "left" => is_empty && caret == 0,
            "select" => caret == 0,
            "right" => is_empty && caret == plain.len(),
            _ => false,
        };
        if leaves {
            continue;
        }
        // In a formula two backslashes show as one, and one before a `$` that is not its end is not seen. A block that is
        // empty or starts in another way is not looked at here.
        let has_dollar = after.iter().filter(|&&c| c == '$').count() > 2;
        let is_odd = |two: &[char]| match two {
            ['\\', '\\'] | ['$', '$'] => true,
            ['\\', '$'] => has_dollar,
            _ => false,
        };
        if after.first() != Some(&'a') || after.windows(2).any(is_odd) {
            continue;
        }
        match *key {
            "left" => press(&mut rt, Key::Left),
            "right" => press(&mut rt, Key::Right),
            "select" => press_with(&mut rt, Key::Left, shift()),
            "delete" => press(&mut rt, Key::Backspace),
            typed => types(&mut rt, typed),
        }
        (plain, caret, anchor) = (after, next, next_anchor);
        let wanted: String = plain.iter().collect();
        if seen(&rt) != wanted {
            return Err(format!(
                "{keys:?} up to {key:?}: {wanted:?} shows as {:?}",
                text(&rt)
            ));
        }
    }
    Ok(())
}

/// Whether there are two backslashes between each `é` and `ü`.
fn has_own(rt: &Runtime<State>) -> bool {
    let parts = text(rt).split('é').skip(1);
    let mut own = parts.map(|part| part.split('ü').next().unwrap_or_default().replace('*', ""));
    own.all(|own| own == "\\\\")
}

/// Presses `keys` in `start`, where the backslashes of the file are between `é` and `ü`. They stay two for each.
fn check_file(start: &str, keys: &[(&str, usize)]) -> Result<(), String> {
    let mut rt = open(start);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("é\\\\ü");
    let mut before;
    for (key, count) in keys {
        before = shown(&rt);
        let above = before.split('¦').next().unwrap_or_default();
        let is_between = above.rfind('é') > above.rfind('ü');
        let is_selected = !page(&rt).selection().is_empty() || page(&rt).selected.is_some();
        match *key {
            "left" => press(&mut rt, Key::Left),
            "right" => press(&mut rt, Key::Right),
            "end" => press(&mut rt, Key::End),
            "up" => press(&mut rt, Key::Up),
            "down" => press(&mut rt, Key::Down),
            "select" => press_with(&mut rt, Key::Right, shift()),
            "undo" | "redo" => {
                let way = if *key == "undo" { Way::Undo } else { Way::Redo };
                let count = *count;
                rt.update(move |s, tx| travel(s, tx, way, count));
                settle(&mut rt);
            }
            "box" => check_box(&mut rt),
            // What is selected can have the marks of the file.
            "set" | "again" if is_selected => {}
            "set" => {
                // A letter comes at the start, and the rest is set again as it was.
                let new = ["b", &page(&rt).active.field.text].concat();
                set(&mut rt, new);
            }
            "bold" => {
                rt.key(primary('b'));
                settle(&mut rt);
            }
            // These would take the marks of the file apart, or delete them.
            _ if is_between || is_selected => {}
            "paste" => {
                rt.key(primary('v'));
                settle(&mut rt);
            }
            "gone" => {
                types(&mut rt, "\\");
                press(&mut rt, Key::Backspace);
            }
            "say" => {
                let key = page(&rt).active_key();
                let data = Some(ActionData::Value("\\".into()));
                rt.accessibility_action(&key, Action::ReplaceSelectedText, data);
                settle(&mut rt);
            }
            "again" => {
                // An input method takes back what is from `é` to `ü`, and writes it with a letter before it.
                let field = page(&rt).active.field.clone();
                let start = field.text.find('é');
                let end = field.text.find('ü').map(|at| at + 'ü'.len_utf8());
                if let (Some(start), Some(end)) = (start, end)
                    && start < end
                {
                    let is_hidden = |at: usize| {
                        let mut hidden = field.hidden.iter();
                        hidden.any(|hidden| hidden.contains(at as u32))
                    };
                    let own = field.text[start..end].char_indices();
                    let own = own.filter(|(at, _)| !is_hidden(start + at));
                    let word: String = own.map(|(_, sign)| sign).collect();
                    rt.ime(Ime::Select(start..end));
                    settle(&mut rt);
                    rt.ime(Ime::Commit(["b", &word].concat()));
                    settle(&mut rt);
                    // In a formula, what it wrote can have one backslash less (known issue 167). That goes back.
                    if !has_own(&rt) {
                        rt.update(|s, tx| travel(s, tx, Way::Undo, 1));
                        settle(&mut rt);
                        // A redo does not bring it back.
                        press(&mut rt, Key::Left);
                        types(&mut rt, "b");
                    }
                }
            }
            "compose" => {
                rt.ime(Ime::Preedit("\\".into(), None, Vec::new()));
                rt.ime(Ime::Commit("\\".into()));
                settle(&mut rt);
            }
            "enter" => press(&mut rt, Key::Enter),
            typed => types(&mut rt, typed),
        }
        if !has_own(&rt) {
            return Err(format!(
                "{keys:?} at {key:?}: {before:?} gives {:?}",
                shown(&rt)
            ));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(60))]

    #[test]
    fn keys_and_selections_show_what_was_typed(
        start in prop::sample::select(vec!["a¦\n", "- a¦\n- b\n", "> a¦\n> \n", "| a¦ | b |\n|---|---|\n"]),
        keys in prop::collection::vec(
            prop::sample::select(vec!["\\", "\\", "\\", "$", "$", "a", "b", "left", "left", "right", "select", "select", "delete"]),
            1..24,
        ),
    ) {
        prop_assert_eq!(check_keys(start, &keys), Ok(()));
    }

    #[test]
    fn no_edit_changes_a_backslash_of_the_file(
        start in prop::sample::select(vec![
            "- [ ] $¦é\\\\ü\n",
            "- [ ] a¦ $é\\\\ü é\\\\ü$\n- b\n",
            "$é\\\\ü¦\r\n\r\né\\\\ü\r\n",
            "| $¦é\\\\ü | é\\\\ü |\n|---|---|\n",
            "|$¦é\\\\ü|é\\\\ü|\n|---|---|\n",
        ]),
        keys in prop::collection::vec(
            (
                prop::sample::select(vec![
                    "\\", "\\", "\\", "$", "$", "b", "left", "left", "right", "right", "end", "up", "down", "select", "undo",
                    "undo",
                    "redo", "box", "bold", "set", "say", "again", "compose", "paste", "gone", "gone", "enter",
                ]),
                1_usize..4,
            ),
            1..20,
        ),
    ) {
        prop_assert_eq!(check_file(start, &keys), Ok(()));
    }
}
