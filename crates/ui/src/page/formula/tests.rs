//! Opening, leaving and changing a formula by the keys and the mouse. Without its drawing, a formula shows its TeX, and all
//! else is the same.

use nagira_core::history::StepKind;
use rune::{Ime, Key, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::tests::{click_at, field_rect, open, open_at, page, rect_of, shown, text};
use crate::State;
use crate::document::undo::Way;
use crate::tests::helpers::{centre, primary, settle};

/// The page of `text` with its formula at `|` open. The caret is at the end of the TeX.
fn opened(text: &str) -> Runtime<State> {
    let mut rt = open(text);
    open_here(&mut rt);
    rt
}

fn open_here(rt: &mut Runtime<State>) {
    rt.update(|s, _| {
        s.on_page(|page, doc| {
            let place = page.formula_at(doc.text(), page.caret());
            assert!(page.open_formula(doc.text(), place.expect("a formula"), usize::MAX));
        });
    });
    settle(rt);
}

fn types(rt: &mut Runtime<State>, typed: &str) {
    for character in typed.chars() {
        press(rt, Key::Text(character.to_string()));
    }
}

/// What the field of the open formula shows, with `|` at the caret.
fn tex(rt: &Runtime<State>) -> Option<String> {
    let edit = page(rt).open_edit()?;
    let mut tex = edit.text.clone();
    tex.insert(edit.focus, '|');
    assert!(edit.focused, "{tex}");
    Some(tex)
}

fn hit(rt: &mut Runtime<State>, shortcut: char) {
    rt.key(primary(shortcut));
    settle(rt);
}

fn undo(rt: &mut Runtime<State>) {
    hit(rt, 'z');
}

fn redo(rt: &mut Runtime<State>) {
    hit(rt, 'y');
}

fn steps(rt: &Runtime<State>) -> Vec<StepKind> {
    let doc = rt.state.doc.as_ref().expect("the document");
    doc.steps(Way::Undo)
}

#[test]
fn opening_and_leaving_changes_nothing() {
    // The caret goes behind the formula.
    for (before, after) in [
        ("a $", "$ b"),
        ("a $$", "$$ b"),
        ("a $`", "`$ b"),
        ("# $", "$"),
        ("[a $", "$ b](u)"),
        ("- a **$", "$ b**"),
        ("> $$\r\n> ", "\r\n> $$\r\n"),
        ("| a | $y$ $", "$ |\n|---|---|\n| b | c |\n"),
    ] {
        let source = [before, "x", after].concat();
        let mut rt = open_at(&source, before.len() as u32 + 1);
        open_here(&mut rt);
        assert_eq!(tex(&rt).as_deref(), Some("x|"), "{source:?}");
        press(&mut rt, Key::Escape);
        assert_eq!((tex(&rt), text(&rt)), (None, &*source));
        types(&mut rt, " z");
        let sign = after.rfind(['$', '`']).expect("a sign") + 1;
        let typed = [before, "x", &after[..sign], " z", &after[sign..]].concat();
        assert_eq!(text(&rt), typed);
    }
}

#[test]
fn a_backslash_is_doubled_in_text_and_not_in_a_formula() {
    let mut rt = open("a |\n");
    types(&mut rt, "\\$\\pi");
    assert_eq!(text(&rt), "a \\\\$\\\\pi\n");
    types(&mut rt, "$");
    assert_eq!(shown(&rt), "a \\\\$\\pi$|\n");
    types(&mut rt, "\\");
    assert_eq!(shown(&rt), "a \\\\$\\pi$\\\\|\n");
    for (before, after) in [
        ("\\\\ $x|$ b", "\\\\ $x\\alpha$ b"),
        ("$$x|$$", "$$x\\alpha$$"),
        ("> $`x|`$\r\n", "> $`x\\alpha`$\r\n"),
        ("| $x|$ |\n|---|\n", "| $x\\alpha$ |\n|---|\n"),
        ("```math\nx|\n```\n", "```math\nx\\alpha\n```\n"),
    ] {
        let at = before.find("x|").expect("a formula") + 1;
        let mut rt = open_at(&before.replacen("x|", "x", 1), at as u32);
        open_here(&mut rt);
        types(&mut rt, "\\alpha");
        assert_eq!(text(&rt), after);
        press(&mut rt, Key::Escape);
        assert_eq!(text(&rt), after);
    }
}

#[test]
fn a_math_block_opens_and_gets_its_frame_again() {
    for (key, forward) in [(Key::Enter, true), (Key::Escape, false)] {
        let source = "a\n\n```math\nx\n```\n\nb\n";
        let mut rt = open_at(source, 12);
        press(&mut rt, Key::Enter);
        assert_eq!(tex(&rt).as_deref(), Some("x|"));
        press(&mut rt, key);
        if forward {
            assert_eq!(text(&rt), "a\n\n```math\nx\n\n```\n\nb\n");
            types(&mut rt, "y");
            assert_eq!(text(&rt), "a\n\n```math\nx\ny\n```\n\nb\n");
        } else {
            assert_eq!(text(&rt), source);
            assert_eq!(page(&rt).own_drawn(), Some(1));
        }
    }
}

#[test]
fn an_empty_math_block_stays() {
    let mut rt = open_at("```math\nx\n```\n", 8);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), "```math\n\n```\n");
    assert_eq!(tex(&rt).as_deref(), Some("|"));
    types(&mut rt, "y");
    assert_eq!(text(&rt), "```math\ny\n```\n");
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    assert_eq!(page(&rt).own_drawn(), Some(0));
    assert_eq!(text(&rt), "```math\n\n```\n");
}

#[test]
fn the_keys_lead_out_at_the_ends() {
    let start = |rt: &mut Runtime<State>| press(rt, Key::Home);
    let mut rt = opened("a $xy|$ b");
    press(&mut rt, Key::Left);
    assert_eq!(tex(&rt).as_deref(), Some("x|y"));
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Left);
    assert_eq!((tex(&rt), shown(&rt)), (None, "a |$xy$ b".to_owned()));

    let mut rt = opened("a $xy|$ b");
    press(&mut rt, Key::Right);
    assert_eq!((tex(&rt), shown(&rt)), (None, "a $xy$| b".to_owned()));

    // At an end, these do nothing.
    let mut rt = opened("a $xy|$ b");
    press(&mut rt, Key::Delete);
    press(&mut rt, Key::Tab);
    start(&mut rt);
    press(&mut rt, Key::Backspace);
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(tex(&rt).as_deref(), Some("|xy"));
    assert_eq!(text(&rt), "a $xy$ b");

    // One line closes with Enter, more get another one.
    press(&mut rt, Key::Enter);
    assert_eq!((tex(&rt), shown(&rt)), (None, "a $xy$| b".to_owned()));
    let mut rt = opened("$$\nxy|\n$$");
    press(&mut rt, Key::Enter);
    assert_eq!(tex(&rt).as_deref(), Some("xy\n|"));
}

#[test]
fn up_and_down_go_to_the_lines_beside_it() {
    for (key, caret) in [(Key::Up, 0..3), (Key::Down, 11..15)] {
        let mut rt = opened("one\n\n$x|$\n\ntwo\n");
        press(&mut rt, key);
        settle(&mut rt);
        assert_eq!(tex(&rt), None);
        assert!(caret.contains(&page(&rt).caret()), "{}", shown(&rt));
    }
    let mut rt = opened("one\n\n$$\nx\ny|\n$$\n\ntwo\n");
    press(&mut rt, Key::Up);
    assert_eq!(tex(&rt).as_deref(), Some("x|\ny"));
}

#[test]
fn typed_text_goes_into_the_formula() {
    let waits: &[(&str, &[(&str, &str)])] = &[
        ("$x|$", &[(" ", "$x$"), ("+", "$x +$")]),
        ("$x|$", &[("\\", "$x$"), (",", "$x\\,$")]),
        ("$x|$", &[("\\", "$x$"), ("$", "$x\\$$")]),
        ("a\r\n$x|$ b\r\n", &[("y", "a\r\n$xy$ b\r\n")]),
        ("$$\na|\n$$", &[("\n", "$$\na\n$$"), ("b", "$$\na\nb\n$$")]),
        (
            "> $$\r\n> a|\r\n> $$\r\n",
            &[
                ("\n", "> $$\r\n> a\r\n> $$\r\n"),
                ("b", "> $$\r\n> a\r\n> b\r\n> $$\r\n"),
            ],
        ),
        (
            "$$\na|\n$$",
            &[
                ("\n", "$$\na\n$$"),
                ("+", "$$\na\n+\n$$"),
                (" ", "$$\na\n+ \n$$"),
                ("b", "$$\na + b\n$$"),
            ],
        ),
    ];
    for (before, keys) in waits {
        let mut rt = opened(before);
        for (key, after) in *keys {
            if *key == "\n" {
                press(&mut rt, Key::Enter);
            } else {
                types(&mut rt, key);
            }
            assert_eq!(text(&rt), *after, "{key:?} in {before:?}");
            assert!(tex(&rt).is_some(), "{key:?} in {before:?}");
        }
        while !steps(&rt).is_empty() {
            undo(&mut rt);
        }
        assert_eq!(text(&rt), before.replacen('|', "", 1));
        assert!(tex(&rt).is_some());
    }
}

#[test]
fn what_no_signs_can_hold_is_not_written() {
    let mut rt = opened("a ` b $x|$");
    types(&mut rt, "`");
    assert_eq!(text(&rt), "a ` b $x$");
    assert_eq!(tex(&rt).as_deref(), Some("x|"));
    assert!(page(&rt).formula_note().is_some());
    types(&mut rt, "y");
    assert_eq!(text(&rt), "a ` b $xy$");
    assert!(page(&rt).formula_note().is_none());
}

#[test]
fn an_emptied_formula_can_be_typed_again() {
    for (before, left, after) in [
        ("$x|$", "", "$y$"),
        ("a **$x|$** b", "a  b", "a **$y$** b"),
        ("a $`x|`$s", "a s", "a $`y`$s"),
        // Without the formula, these begin another block.
        ("$x|$ - b", "", "$y$ - b"),
        ("$x|$# b", "", "$y$# b"),
        ("> $x|$> b", "", "> $y$> b"),
        ("- $x|$[ ] a", "", "- $y$[ ] a"),
        ("- $x|$\n- b", "- \n- b", "- $y$\n- b"),
        (
            "a\r\n\r\n$$\r\nx|\r\n$$\r\n\r\nb",
            "",
            "a\r\n\r\n$$\r\ny\r\n$$\r\n\r\nb",
        ),
    ] {
        let source = before.replacen('|', "", 1);
        let mut rt = opened(before);
        press(&mut rt, Key::Backspace);
        assert!(!text(&rt).contains('$'), "{:?}", text(&rt));
        if !left.is_empty() {
            assert_eq!(text(&rt), left);
        }
        let gone = text(&rt).to_owned();
        assert_eq!(tex(&rt).as_deref(), Some("|"));
        if !before.contains('`') {
            types(&mut rt, "\\");
            assert_eq!(text(&rt), gone, "it waits");
            press(&mut rt, Key::Backspace);
        }
        types(&mut rt, "y");
        assert_eq!(text(&rt), after);
        assert_eq!(tex(&rt).as_deref(), Some("y|"));
        undo(&mut rt);
        assert_eq!(text(&rt), gone);
        undo(&mut rt);
        assert_eq!(text(&rt), source);
        redo(&mut rt);
        assert_eq!(text(&rt), gone);
        redo(&mut rt);
        assert_eq!(text(&rt), after);
    }
}

#[test]
fn an_emptied_formula_in_a_heading_stays_one_line() {
    let mut rt = opened("# $$x|$$");
    press(&mut rt, Key::Backspace);
    paste(&mut rt, "a % c\nb");
    assert_eq!(text(&rt), "# $$a b$$");
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Enter);
    assert_eq!((tex(&rt), text(&rt)), (None, "# "));
}

#[test]
fn the_panel_of_an_emptied_formula_is_below_its_row() {
    // The row is above the table, and the caret is on both.
    let mut rt = opened("$x|$\n| a |\n|---|\n| b |\n");
    press(&mut rt, Key::Backspace);
    settle(&mut rt);
    let row = field_rect(&rt, 0);
    let field = rect_of(&rt, &page(&rt).active_target().key());
    let [_, y, _, _] = rect_of(&rt, &page(&rt).active_key());
    assert!(
        field[1] < y && y < row[1] + row[3],
        "{y}, {field:?}, {row:?}"
    );
}

#[test]
fn the_paragraph_takes_no_keyboard_from_an_open_formula() {
    let mut rt = opened("ab $x|$ b");
    let key = page(&rt).active_target().key();
    rt.update(move |_, tx| tx.focus(key, false));
    settle(&mut rt);
    types(&mut rt, "y");
    assert_eq!(text(&rt), "ab $xy$ b");
    // Closed, the paragraph has it again.
    press(&mut rt, Key::Escape);
    types(&mut rt, " r");
    assert_eq!(text(&rt), "ab $xy$ r b");
}

#[test]
fn leaving_an_emptied_formula_leaves_no_trace() {
    let leaves: [fn(&mut Runtime<State>); 4] = [
        |rt| press(rt, Key::Escape),
        |rt| press(rt, Key::Left),
        |rt| press(rt, Key::Right),
        |rt| press(rt, Key::Backspace),
    ];
    for leave in leaves {
        let mut rt = opened("a $x|$ b");
        press(&mut rt, Key::Backspace);
        leave(&mut rt);
        assert_eq!((tex(&rt), shown(&rt)), (None, "a | b".to_owned()));
        undo(&mut rt);
        assert_eq!((tex(&rt), shown(&rt)), (None, "a $x$| b".to_owned()));
    }
}

#[test]
fn undo_takes_back_what_waits_first() {
    let mut rt = opened("$$\nx|\n$$");
    types(&mut rt, "y");
    press(&mut rt, Key::Enter);
    assert_eq!(tex(&rt).as_deref(), Some("xy\n|"));
    undo(&mut rt);
    assert_eq!(tex(&rt).as_deref(), Some("xy|"));
    undo(&mut rt);
    assert_eq!((tex(&rt).as_deref(), text(&rt)), (Some("x|"), "$$\nx\n$$"));
    redo(&mut rt);
    assert_eq!(
        (tex(&rt).as_deref(), text(&rt)),
        (Some("xy|"), "$$\nxy\n$$")
    );
}

#[test]
fn undo_opens_no_formula() {
    let mut rt = opened("a $x|$ $z$ b");
    types(&mut rt, "y");
    press(&mut rt, Key::Escape);
    undo(&mut rt);
    assert_eq!((tex(&rt), shown(&rt)), (None, "a $x$| $z$ b".to_owned()));
    redo(&mut rt);
    assert_eq!((tex(&rt), shown(&rt)), (None, "a $xy$| $z$ b".to_owned()));
    // One of another formula closes the open one.
    let at = "a $xy$ $z".len() as u32;
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.set_caret(doc.text(), at));
    });
    open_here(&mut rt);
    undo(&mut rt);
    assert_eq!((tex(&rt), shown(&rt)), (None, "a $x$| $z$ b".to_owned()));
}

#[test]
fn letters_in_a_row_are_one_step() {
    let mut rt = opened("$x|$");
    types(&mut rt, "ab");
    press(&mut rt, Key::Left);
    types(&mut rt, "c");
    press(&mut rt, Key::Escape);
    types(&mut rt, " d");
    assert_eq!(text(&rt), "$xacb$ d");
    assert_eq!(steps(&rt), [StepKind::Typing; 3]);
}

#[test]
fn undo_goes_through_a_change_of_signs() {
    let mut rt = opened("a $x|$ s");
    types(&mut rt, "\\ ");
    assert_eq!(text(&rt), "a $`x\\ `$ s");
    types(&mut rt, "y");
    assert_eq!(text(&rt), "a $x\\ y$ s");
    undo(&mut rt);
    assert_eq!((tex(&rt).as_deref(), text(&rt)), (Some("x|"), "a $x$ s"));
}

fn paste(rt: &mut Runtime<State>, pasted: &str) {
    rt.paste(pasted);
    settle(rt);
}

#[test]
fn a_paste_leaves_the_signs() {
    for pasted in [
        "$a+b$",
        "$$a+b$$",
        "$$\na+b\n$$\n",
        "$`a+b`$",
        "\\(a+b\\)",
        "\\[ a+b \\]",
        "```math\na+b\n```\n",
        "```math\r\na+b\r\n```",
        "a+b",
    ] {
        let mut rt = opened("$x|$");
        paste(&mut rt, pasted);
        assert_eq!(text(&rt), "$xa+b$", "{pasted:?}");
    }
    let mut rt = opened("$x|$");
    paste(&mut rt, "a % b\nc \\% d\n");
    assert_eq!(text(&rt), "$xa c \\% d$");
    // One line too, or its comment would hide the rest of the formula.
    let mut rt = opened("$x|$");
    press(&mut rt, Key::Home);
    paste(&mut rt, "a \\% b% c");
    assert_eq!(text(&rt), "$a \\% bx$");
    for (pasted, after) in [
        (
            "\\begin{matrix}a\\\\% c\nb\\end{matrix}",
            "$\\begin{matrix}a\\\\b\\end{matrix}x$",
        ),
        // The space is a part of the command.
        ("\\(a\\ \\)", "$a\\ x$"),
        ("\\[ a\\\\ \\]", "$a\\\\x$"),
        ("\\(a\\\n\\)", "$a\\ x$"),
        // No sign: the line break before it takes the `\`.
        ("\\(a\\\\)", "$\\(a\\\\)x$"),
        // The line break belongs to the comment.
        ("\\text{a%\nb}", "$\\text{ab}x$"),
        ("\\alpha% c\n  b", "$\\alpha  bx$"),
        ("\\text{a% c\n b}", "$\\text{a b}x$"),
        ("\\alpha %c\nb", "$\\alpha bx$"),
        ("\\alpha% c\n@b", "$\\alpha @bx$"),
        ("\\url{a\\%20b}", "$\\url{a\\%20b}x$"),
        ("\\frac12% c\n + b", "$\\frac12 + bx$"),
    ] {
        let mut rt = opened("$x|$");
        press(&mut rt, Key::Home);
        paste(&mut rt, pasted);
        assert_eq!(text(&rt), after, "{pasted:?}");
    }
    // A line break with a height has a bracket too.
    let mut rt = opened("$x|$");
    paste(&mut rt, "\\[ a \\\\[2pt] b \\]");
    assert_eq!(text(&rt), "$xa \\\\[2pt] b$");
    let mut rt = opened("$x|$");
    paste(&mut rt, "\\(a\\)+\\(b\\)");
    assert_eq!(text(&rt), "$x\\(a\\)+\\(b\\)$");
    let mut rt = opened("$$\nx|\n$$");
    paste(&mut rt, "\r\na % b\r\nc");
    assert_eq!(text(&rt), "$$\nx\na % b\nc\n$$");
}

#[test]
fn a_paste_comes_in_whole_or_not_at_all() {
    for (pasted, after) in [
        ("```math foo\na\n```", "$` x```math foo a ``` `$"),
        ("```math foo", "$x```math foo$"),
        ("~~~math {a}\nb\n~~~", "$x~~~math {a} b ~~~$"),
        ("```math \na\n```", "$xa$"),
    ] {
        let mut rt = opened("$x|$");
        paste(&mut rt, pasted);
        assert_eq!(text(&rt), after, "{pasted:?}");
    }
    // What is behind the caret in its line would be a part of the comment.
    for (before, pasted, after) in [
        ("$$\nx|y\nz\n$$", "a % c", None),
        ("$$\nx|y\nz\n$$", "a\nb % c", None),
        ("$$\nx\\|y\nz\n$$", "\\% c", None),
        ("```math\nx|y\n```", "%", None),
        ("$$\nx|\nz\n$$", "a % c", Some("$$\nxa % c\nz\n$$")),
        ("$$\nx|y\nz\n$$", "a % c\n", Some("$$\nxa % c\ny\nz\n$$")),
        ("$$\nx|y\nz\n$$", "a \\% c", Some("$$\nxa \\% cy\nz\n$$")),
        ("$$\nx % |y\nz\n$$", "a % c", Some("$$\nx % a % cy\nz\n$$")),
    ] {
        let mut rt = opened(before);
        let (_, behind) = before.split_once('|').expect("a caret");
        let (behind, _) = behind.rsplit_once('\n').expect("a last line");
        for _ in behind.chars() {
            press(&mut rt, Key::Left);
        }
        paste(&mut rt, pasted);
        let source = before.replacen('|', "", 1);
        assert_eq!(text(&rt), after.unwrap_or(&source), "{pasted:?}");
        let has_note = page(&rt).formula_note().is_some();
        assert_eq!(has_note, after.is_none(), "{pasted:?}");
    }
}

#[test]
fn a_paste_with_a_doubtful_comment_is_refused() {
    for (source, pasted) in [
        ("$$\n\\foo a\\|%b\n$$", "x"),
        ("$$\n\\foo a|\\%b\n$$", "\\"),
        ("$\\foo a\\|%b$", "x"),
        ("$\\foo a|\\%b$", "\\"),
    ] {
        let mut rt = opened(source);
        go_to(&mut rt, source);
        paste(&mut rt, pasted);
        assert_eq!(text(&rt), source.replacen('|', "", 1), "{pasted:?}");
    }
    let doubtful = [
        "\\href{http://a/%20c}{d} % e",
        "\\href% c\n{a%20}{d}",
        "\\url{a%20b\\%}%c",
        "\\url%20",
        "\\path{a%20b}",
        "\\verb|%|",
        "\\verb|a% b",
        "\\includegraphics[height=1em]{a%20b}% c",
        "\\def\\a{b% c\n}",
        // The reader knows a line break only in a grid.
        "\\\\% a",
        "\\ce{H2% c\n}",
        "\\color{red%\n}{a}",
        // It has no end.
        "\\frac{a% c\n",
    ];
    for pasted in doubtful {
        let mut rt = opened("a $x+y|$ b");
        press_with(&mut rt, Key::Left, shift());
        paste(&mut rt, pasted);
        assert_eq!(text(&rt), "a $x+y$ b", "{pasted:?}");
        assert!(page(&rt).formula_note().is_some(), "{pasted:?}");
        types(&mut rt, "z");
        assert_eq!(text(&rt), "a $x+z$ b", "{pasted:?}");
        // Where a line can end, all comes in as it is.
        let mut rt = opened("$$\nx|\n$$");
        paste(&mut rt, pasted);
        assert_eq!(
            text(&rt),
            format!("$$\nx{}\n$$", pasted.trim_end_matches('\n'))
        );
    }
    // What is around it counts too.
    let mut rt = opened("$\\url{a|$");
    paste(&mut rt, "%20b");
    assert_eq!(text(&rt), "$\\url{a$");
    let mut rt = opened("$|x$");
    types(&mut rt, "\\");
    paste(&mut rt, "\\% c");
    assert_eq!(text(&rt), "$x$");
    let mut rt = opened("$a % b|$");
    paste(&mut rt, "c % d\ne");
    assert_eq!(text(&rt), "$a % b$");
}

#[test]
fn copy_and_cut_take_the_tex() {
    let mut rt = opened("a $xy|$ b");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let copied = || board.content().map(|content| content.text().to_owned());
    press_with(&mut rt, Key::Left, shift());
    hit(&mut rt, 'c');
    assert_eq!(copied().as_deref(), Some("y"));
    hit(&mut rt, 'a');
    hit(&mut rt, 'x');
    assert_eq!(copied().as_deref(), Some("xy"));
    assert_eq!(text(&rt), "a  b");
    assert_eq!(tex(&rt).as_deref(), Some("|"));
}

#[test]
fn composed_text_is_written_when_it_is_done() {
    let mut rt = opened("a $x|$ b");
    rt.ime(Ime::Preedit("に".into(), Some((3, 3)), Vec::new()));
    settle(&mut rt);
    assert_eq!(text(&rt), "a $x$ b");
    rt.ime(Ime::Commit("日".into()));
    settle(&mut rt);
    assert_eq!(text(&rt), "a $x日$ b");
    undo(&mut rt);
    assert_eq!((tex(&rt).as_deref(), text(&rt)), (Some("x|"), "a $x$ b"));
}

#[test]
fn other_edits_close_it() {
    let mut rt = opened("- [ ] a\n\n$x|$");
    types(&mut rt, "\\");
    super::super::tests::click_box(&mut rt, 0);
    assert_eq!(text(&rt), "- [x] a\n\n$x$");
    assert_eq!(tex(&rt), None);
    types(&mut rt, "y");
    assert_eq!(
        text(&rt).matches('y').count(),
        1,
        "the page has the keyboard"
    );
}

#[test]
fn no_command_changes_an_open_formula() {
    use crate::commands::{Command, state};
    let rt = opened("a $x|$ b");
    for command in Command::all() {
        assert!(!state(&rt.state, command).can_apply, "{command:?}");
    }
    let mut rt = opened("a $x|$ b");
    hit(&mut rt, 'b');
    assert_eq!(text(&rt), "a $x$ b");
    assert!(tex(&rt).is_some());
}

#[test]
fn a_click_in_the_panel_goes_to_its_place() {
    let mut rt = opened("a $xyz|$ b");
    let [x, y, _, h] = rect_of(&rt, &page(&rt).active_key());
    click_at(&mut rt, x + 1.0, y + h / 2.0);
    assert_eq!(tex(&rt).as_deref(), Some("|xyz"));
    // On the padding beside the field, nothing happens.
    click_at(&mut rt, x - 9.0, y + h / 2.0);
    assert_eq!(tex(&rt).as_deref(), Some("|xyz"));
    types(&mut rt, "w");
    assert_eq!(text(&rt), "a $wxyz$ b");
}

#[test]
fn a_click_elsewhere_closes_it() {
    let mut rt = opened("one\n\na $x|$ b\n");
    types(&mut rt, "\\");
    let [x, y, _, h] = field_rect(&rt, 0);
    click_at(&mut rt, x + 1.0, y + h / 2.0);
    assert_eq!(
        (tex(&rt), shown(&rt)),
        (None, "|one\n\na $x$ b\n".to_owned())
    );
    types(&mut rt, "z");
    assert_eq!(text(&rt), "zone\n\na $x$ b\n");
}

#[test]
fn a_click_on_a_math_block_opens_it() {
    let mut rt = open("|a\n\n```math\nx\n```\n");
    let key = rt.state.page_row_key(page(&rt).ids[1]);
    let (x, y) = centre(rect_of(&rt, &key));
    click_at(&mut rt, x, y);
    assert_eq!(tex(&rt).as_deref(), Some("x|"));
    press(&mut rt, Key::Escape);
    assert_eq!(page(&rt).own_drawn(), Some(1));
}

#[test]
fn source_edit_has_the_caret_in_the_formula() {
    use crate::mode::Mode;
    use crate::show_mode;
    let mut rt = opened("a $x\\alpha|$ b");
    press(&mut rt, Key::Left);
    rt.update(|s, tx| show_mode(s, tx, Mode::Source));
    settle(&mut rt);
    let doc = rt.state.doc.as_ref().expect("the document");
    assert_eq!(doc.text(), "a $x\\alpha$ b");
    assert_eq!(doc.edit.focus, 9);
    rt.update(|s, tx| show_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    assert_eq!(tex(&rt), None);
}

#[test]
fn a_file_read_again_keeps_it_open() {
    for (now, is_open) in [("a $x+y$ c", true), ("a", false)] {
        let mut rt = opened("a $x+y|$ b");
        rt.update(move |s, _| {
            s.reload_shown(crate::Loaded {
                items: Vec::new(),
                has_bom: false,
                text: now.to_owned(),
            });
        });
        settle(&mut rt);
        assert_eq!(page(&rt).is_formula_open(), is_open, "{now:?}");
        types(&mut rt, "z");
        let after = if is_open { "a $x+yz$ c" } else { "az" };
        assert_eq!(text(&rt), after);
    }
}

#[test]
fn a_double_click_on_a_formula_leaves_it_open() {
    let mut rt = open("|a\n\n```math\nx\n```\n");
    let key = rt.state.page_row_key(page(&rt).ids[1]);
    let (x, y) = centre(rect_of(&rt, &key));
    click_at(&mut rt, x, y);
    click_at(&mut rt, x, y);
    assert_eq!(tex(&rt).as_deref(), Some("x|"));
}

/// Composes a letter in the open formula.
fn compose(rt: &mut Runtime<State>) {
    rt.ime(Ime::Preedit("に".into(), Some((3, 3)), Vec::new()));
    settle(rt);
}

#[test]
fn text_is_composed_in_a_math_block() {
    let mut rt = open_at("a\n\n```math\nx\n```\n", 12);
    press(&mut rt, Key::Enter);
    compose(&mut rt);
    assert!(page(&rt).is_formula_open());
    rt.ime(Ime::Commit("日".into()));
    settle(&mut rt);
    assert_eq!(text(&rt), "a\n\n```math\nx日\n```\n");
    assert_eq!(tex(&rt).as_deref(), Some("x日|"));
}

#[test]
fn a_press_elsewhere_writes_what_is_composed() {
    let mut rt = opened("one\n\na $x|$ b\n");
    compose(&mut rt);
    let [x, y, _, h] = field_rect(&rt, 0);
    click_at(&mut rt, x + 1.0, y + h / 2.0);
    settle(&mut rt);
    assert_eq!(shown(&rt), "|one\n\na $xに$ b\n");
    assert_eq!(tex(&rt), None);
    undo(&mut rt);
    assert_eq!(text(&rt), "one\n\na $x$ b\n");
}

#[test]
fn a_long_paste_takes_no_time() {
    let addresses = "\\url{".repeat(200_000);
    let verbs: String = ('a'..='z')
        .map(|sign| format!("\\verb{sign}").repeat(9_000))
        .collect();
    let start = std::time::Instant::now();
    for tex in [
        addresses,
        verbs,
        "a%\n".repeat(300_000),
        "\\".repeat(1_000_001),
    ] {
        super::typing::as_one_line(&tex, ["", ""]);
    }
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

/// Puts the caret of the open formula of `source` where the `|` is.
fn go_to(rt: &mut Runtime<State>, source: &str) {
    let place = source.find('|').expect("a caret");
    let behind = source[place + 1..].trim_end_matches(['$', '\n']);
    for _ in behind.chars() {
        press(rt, Key::Left);
    }
}

#[test]
fn a_key_goes_on_from_where_the_caret_is_seen_after_a_change_of_mode() {
    use crate::mode::Mode;
    let keys = [
        (Key::Backspace, "ab $x+y$| two"),
        (Key::Delete, "ab $`x+y`$|two"),
        (Key::Enter, "ab $x+y$\n\n|two"),
        (Key::Text("z".to_owned()), "ab $`x+y`$z| two"),
    ];
    for mode in [Mode::Read, Mode::Source] {
        for (key, after) in keys.clone() {
            let mut rt = opened("ab $x+|y$ two");
            rt.update(move |s, tx| crate::show_mode(s, tx, mode));
            rt.update(|s, tx| crate::show_mode(s, tx, Mode::Edit));
            settle(&mut rt);
            press(&mut rt, key.clone());
            assert_eq!(shown(&rt), after, "{key:?}");
            let selected = page(&rt).selection().is_empty();
            assert_eq!(selected, key != Key::Backspace);
        }
    }
}

#[test]
fn backspace_takes_a_dollar_that_made_a_formula_at_the_start_of_a_block() {
    for before in [
        "|w$ x",
        "one\n\n|5$ x",
        "- a\n- |w$ x",
        "# |w$ x",
        "> |w$ x",
        "> a\r\n>\r\n> |w$ x\r\n",
        "ab |`co`$ x",
    ] {
        let mut rt = open(before);
        types(&mut rt, "$");
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), before);
    }
    let table = "|w$ x|b|\n|---|---|\n";
    let mut rt = open_at(table, 1);
    types(&mut rt, "$");
    assert_eq!(text(&rt), "|$w$ x|b|\n|---|---|\n");
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), table);
    // Another key was between, which nothing could be made of.
    let mut rt = open("ab |`co`$ x");
    types(&mut rt, "$");
    press(&mut rt, Key::Delete);
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), "ab$`co`$ x");
}

#[test]
fn a_selection_over_blocks_that_ends_in_a_formula_stays() {
    use crate::mode::Mode;
    let source = "one\n\nab $x+y$ two";
    for (anchor, caret) in [(1, 11), (11, 1)] {
        let mut rt = open_at(source, 0);
        rt.update(move |s, tx| {
            crate::show_mode(s, tx, Mode::Source);
            let doc = s.doc.as_mut().expect("the document");
            doc.set_selection(anchor, caret);
            crate::show_mode(s, tx, Mode::Edit);
        });
        settle(&mut rt);
        let range = page(&rt).ends().range();
        assert!(range.start == 1 && range.end >= 11, "{range:?}");
        press(&mut rt, Key::Backspace);
        assert!(
            text(&rt).starts_with('o') && !text(&rt).contains('b'),
            "{:?}",
            text(&rt)
        );
    }
}
