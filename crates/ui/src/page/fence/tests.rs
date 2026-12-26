//! Headless tests of Enter on the line of a fence that was just typed, and of one that was not.

use rune::a11y::{Action, ActionData};
use rune::{Ime, Key, KeyEvent, Mods, Runtime};

use crate::State;
use crate::page::Where;
use crate::page::input::tests::{editing, files};
use crate::page::keys::tests::{press, press_all, press_with, shift};
use crate::page::selected::Selected;
use crate::page::tests::{
    assert_focused, change, click_at, click_box, field_rect, open, open_at, page, put_caret,
    rect_of, shown, text,
};
use crate::tests::helpers::{primary, settle};

/// Presses `keys`, and checks the document and the caret.
fn goes(before: &str, keys: &str, after: &str) {
    let mut rt = open(before);
    press_all(&mut rt, keys);
    assert_eq!(shown(&rt), after, "{keys:?} in {before:?}");
    assert_focused(&rt, after);
}

/// Takes the last mark of a fence of the file, which no key does while its tag is open. The caret is behind it.
fn shorten(rt: &mut Runtime<State>) {
    let caret = page(rt).caret() as usize;
    change(rt, caret - 1..caret, "");
}

/// Makes text of a fence of the file with a backtick at the caret, which no key does while its tag is open.
fn spoil(rt: &mut Runtime<State>) {
    let caret = page(rt).caret() as usize;
    change(rt, caret..caret, "`");
}

fn hit(rt: &mut Runtime<State>, shortcut: char) {
    rt.key(primary(shortcut));
    settle(rt);
}

/// Makes what is typed next a step of its own, as a pause does.
fn pause(rt: &mut Runtime<State>) {
    rt.state.doc.as_mut().expect("the document").end_run();
}

fn commit(rt: &mut Runtime<State>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
    rt.ime(Ime::Commit(text.into()));
    settle(rt);
}

#[test]
fn enter_ends_the_code_of_a_fence_that_was_typed() {
    goes("|", "```\n", "```\n|\n```");
    goes("|", "```rust\nx", "```rust\nx|\n```");
    goes("|", "~~~~\n", "~~~~\n|\n~~~~");
    goes("a|\n\nb\n", "\n```\nx", "a\n\n```\nx|\n```\n\nb\n");
    goes(
        "a|\r\n\r\nb",
        "\n```\n",
        "a\r\n\r\n```\r\n|\r\n```\r\n\r\nb",
    );
    goes("- a|\n- b", "\n```\n", "- a\n- ```\n  |\n  ```\n- b");
    goes("> a|", "\n```\n", "> a\n>\n> ```\n> |\n> ```");
    goes(
        "|\n\n```js\na\n```\n\nb",
        "```\n",
        "```\n|\n```\n\n```js\na\n```\n\nb",
    );
}

#[test]
fn the_blocks_below_are_what_they_were() {
    let below = "# b\n\n```js\nc\n```\n\n- d\n";
    let mut rt = open(&format!("|\n\n{below}"));
    let kinds = |rt: &Runtime<State>| -> Vec<_> {
        let pieces = page(rt).split.pieces.iter();
        pieces.map(|piece| piece.kind).collect()
    };
    let was = kinds(&rt);
    press_all(&mut rt, "```rust");
    assert_eq!(kinds(&rt).len(), 2, "the code goes on to the next fence");
    press_all(&mut rt, "\n");
    assert_eq!(kinds(&rt)[1..], was);
    assert!(text(&rt).ends_with(below));
    assert_eq!(page(&rt).active.place, Where::Piece(0));
}

#[test]
fn shift_enter_does_the_same() {
    let mut rt = open("|\n\na");
    press_all(&mut rt, "```rust");
    press_with(&mut rt, Key::Enter, shift());
    assert_eq!(shown(&rt), "```rust\n|\n```\n\na");
}

#[test]
fn shift_enter_deletes_what_is_selected_on_the_line_first() {
    for (before, after) in [
        ("|\n\na", "```rust\n|\n```\n\na"),
        ("- |\r\n- b", "- ```rust\r\n  |\r\n  ```\r\n- b"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, "```rusty");
        press_with(&mut rt, Key::Left, shift());
        press_with(&mut rt, Key::Enter, shift());
        assert_eq!(shown(&rt), after);
    }
    // On an old fence it still does nothing.
    let mut rt = open("```rusty|\na");
    press_with(&mut rt, Key::Left, shift());
    press_with(&mut rt, Key::Enter, shift());
    assert_eq!(text(&rt), "```rusty\na");
}

#[test]
fn enter_works_from_anywhere_on_the_line() {
    let after = "```rust\n|\n```\n\na";
    let mut rt = open("|\n\na");
    press_all(&mut rt, "```rust");
    for _ in 0..2 {
        press(&mut rt, Key::Left);
    }
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), after);

    let mut rt = open("|\n\na");
    press_all(&mut rt, "```rust");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), after);

    // A click on the line does not leave it.
    let mut rt = open("|\n\na");
    press_all(&mut rt, "```rust");
    let [x, y, _, height] = rect_of(&rt, &page(&rt).active_key());
    click_at(&mut rt, x + 2.0, y + height / 2.0);
    assert_eq!(shown(&rt), "```|rust\n\na");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), after);
}

#[test]
fn a_fence_put_right_is_still_new() {
    goes("|", "````⌫\n", "```\n|\n```");
    goes("|", "```⌫`\n", "```\n|\n```");
    goes("|", "```rusty⌫\n", "```rust\n|\n```");
    let mut rt = open("|");
    press_all(&mut rt, "```rusty");
    press_with(&mut rt, Key::Left, shift());
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```rust\n|\n```", "what is selected goes first");
}

#[test]
fn a_fence_that_was_plain_text_for_a_while_is_still_new() {
    // A backtick after it makes text of the line.
    goes("|\n\nb", "```a`⌫\n", "```a\n|\n```\n\nb");
    goes("|\r\n\r\nb", "```a`c⌫⌫\n", "```a\r\n|\r\n```\r\n\r\nb");
    goes("> - |", "```a`⌫\n", "> - ```a\n>   |\n>   ```");
    // Here the file has that text, or the fence.
    goes("```a`|\n\nb", "⌫\n", "```a\n|\nb");
    let mut rt = open("```a|\n\nb");
    spoil(&mut rt);
    press_all(&mut rt, "⌫\n");
    assert_eq!(shown(&rt), "```a\n|\nb");
}

#[test]
fn a_language_set_in_the_form_leaves_the_fence_as_new_or_old_as_it_was() {
    for (before, keys, after) in [
        ("|\n\na", "```", "```js\n|\n```\n\na"),
        ("|\n\na", "```rust", "```js\n|\n```\n\na"),
        // The caret comes to a place that was inside a character.
        ("|\n\na", "```日本", "```js\n|\n```\n\na"),
        ("|\r\n\r\na", "```日本", "```js\r\n|\r\n```\r\n\r\na"),
        ("```|\n\na", "", "```js\n|\na"),
        ("```日本|\n\na", "", "```js\n|\na"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, keys);
        rt.update(|s, _| {
            let is_set = s.on_page(|page, doc| page.set_language(doc, "js"));
            assert_eq!(is_set, Some(true));
        });
        settle(&mut rt);
        press(&mut rt, Key::Enter);
        assert_eq!(shown(&rt), after, "{keys:?} in {before:?}");
    }
}

#[test]
fn text_an_assistive_tool_puts_on_the_line_leaves_the_fence_as_new_or_old_as_it_was() {
    for (before, keys, after) in [
        ("|\n\na", "```日本", "```j\n|\n```\n\na"),
        ("```日本|\n\na", "", "```j\n|\na"),
        ("```rust|\n\na", "", "```j\n|\na"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, keys);
        let key = page(&rt).active_key();
        let data = Some(ActionData::Value("j".into()));
        assert!(rt.accessibility_action(&key, Action::SetValue, data));
        settle(&mut rt);
        press(&mut rt, Key::Enter);
        assert_eq!(shown(&rt), after, "{keys:?} in {before:?}");
    }
}

#[test]
fn a_language_set_from_an_item_without_text_leaves_the_fence_below_old() {
    // The caret is on the line of the marker, and the item starts with the code of the file.
    for ending in ["\n", "\r\n"] {
        for gap in ["", "\n"] {
            let styled = |text: &str| text.replace('\n', ending);
            let code = |name: &str| format!("  ```{name}\n  c\n  ```\n\nb");
            let mut rt = open(&styled(&format!("- z|\n{gap}{}", code("rust"))));
            press(&mut rt, Key::Backspace);
            rt.update(|s, _| {
                let is_set = s.on_page(|page, doc| page.set_language(doc, "js"));
                assert_eq!(is_set, Some(true));
            });
            settle(&mut rt);
            let named = styled(&format!("- \n{}", code("js")));
            assert_eq!(text(&rt), named);
            press(&mut rt, Key::Enter);
            assert_eq!(text(&rt), named);
        }
    }
}

#[test]
fn a_task_box_leaves_the_fence_as_new_or_old_as_it_was() {
    for (before, keys, is_short, then, after) in [
        ("- [ ] a\n\n|\n\nb", "```", false, "\n", "```\n|\n```\n\nb"),
        ("- [ ] a\n\n```|\n\nb", "", false, "\n", "```\n|\nb"),
        ("- [ ] a\n\n```|\n\nb", "", true, "`\n", "```\n|\nb"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, keys);
        if is_short {
            shorten(&mut rt);
        }
        click_box(&mut rt, 0);
        press_all(&mut rt, then);
        assert_eq!(shown(&rt), format!("- [x] a\n\n{after}"), "{before:?}");
    }
}

#[test]
fn a_fence_typed_in_an_item_above_other_code_is_new() {
    // Without its text, the item starts with the code below, so the caret is on both lines.
    for code in ["```\n  c\n  ```", "~~~\n  c\n  ~~~", "```js\n  c"] {
        for gap in ["", "\n"] {
            let after = format!("- ```\n  x|\n  ```\n{gap}  {code}\n");
            goes(&format!("- z|\n{gap}  {code}\n"), "⌫```\nx", &after);
        }
    }
    goes(
        "- a\n- z|\r\n\r\n  ```\r\n  c",
        "⌫→```\nx",
        "- a\n  - ```\r\n    x|\r\n    ```\r\n\r\n    ```\r\n    c",
    );
}

#[test]
fn a_move_from_an_item_without_text_to_the_fence_below_makes_that_an_old_one() {
    let emptied = || {
        let mut rt = open("- z|\n  ```rust\n  c\n");
        press(&mut rt, Key::Backspace);
        rt
    };
    let mut rt = emptied();
    press(&mut rt, Key::Right);
    press_all(&mut rt, "s\n");
    assert_eq!(shown(&rt), "- \n  ```rsust\n  |c\n");

    let mut rt = emptied();
    let caret = page(&rt).caret();
    put_caret(&mut rt, caret);
    press_all(&mut rt, "s\n");
    assert_eq!(shown(&rt), "- \n  ```srust\n  |c\n");

    // Also after a fence that was typed in the item and deleted.
    let mut rt = emptied();
    press_all(&mut rt, "```⌫⌫⌫");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "- \n  ```rust\n  |c\n");
}

#[test]
fn a_fence_on_another_line_of_the_text_is_new() {
    // Without a backtick, the old fence and the lines around it are one block.
    let mut rt = open("a\n```|\nb\nc");
    shorten(&mut rt);
    press(&mut rt, Key::Right);
    assert_eq!(shown(&rt), "a\n``\n|b\nc");
    press_all(&mut rt, "```\n");
    assert_eq!(shown(&rt), "a\n``\n```b\n|\n```\nc");
}

/// Selects in the page as the mouse does.
fn select(rt: &mut Runtime<State>, anchor: usize, caret: usize) {
    let (anchor, caret) = (anchor as u32, caret as u32);
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select_whole(doc.text(), Selected { anchor, caret }));
    });
    settle(rt);
}

#[test]
fn a_selection_that_goes_to_another_line_of_the_text_leaves_the_fence() {
    for ending in ["\n", "\r\n"] {
        let styled = |text: &str| text.replace('\n', ending);
        // With a backtick behind it, each of the two fences is plain text.
        let mut rt = open(&styled("``|\n```b`\n\nc"));
        press_all(&mut rt, "`a`");
        select(&mut rt, 0, styled("```a`\n```b`").len());
        press(&mut rt, Key::Right);
        assert_eq!(shown(&rt), styled("```a`\n```b`|\n\nc"));
        press_all(&mut rt, "⌫\n");
        assert_eq!(shown(&rt), styled("```a`\n```b\n|\nc"));

        // Escape leaves the caret where the selection ends, which is above its start here.
        let mut rt = open(&styled("a\n\n```b`\n``|\n\nc"));
        press_all(&mut rt, "`a`");
        let start = styled("a\n\n```b`\n```a`").len();
        select(&mut rt, start, styled("a\n\n```b`").len());
        press(&mut rt, Key::Escape);
        assert_eq!(shown(&rt), styled("a\n\n```b`|\n```a`\n\nc"));
        press_all(&mut rt, "⌫\n");
        assert_eq!(shown(&rt), styled("a\n\n```b\n|```a`\n\nc"));
    }
}

#[test]
fn selecting_all_of_the_text_leaves_the_fence() {
    let mut rt = open("``|\n```b`");
    press_all(&mut rt, "`a`");
    hit(&mut rt, 'a');
    press(&mut rt, Key::Right);
    assert_eq!(shown(&rt), "```a`\n```b`|");
    press_all(&mut rt, "⌫\n");
    assert_eq!(shown(&rt), "```a`\n```b\n|");
}

#[test]
fn a_selection_that_stays_on_the_line_keeps_a_new_fence_new() {
    let mut rt = open("``|\nb");
    press_all(&mut rt, "`a`");
    select(&mut rt, 5, 4);
    press_all(&mut rt, "⌫\n");
    assert_eq!(shown(&rt), "```a\n|\n```\nb");
}

#[test]
fn a_fence_put_in_place_of_several_lines_is_new() {
    // The third text has an old fence that lost a backtick in its last line.
    for (before, is_short) in [
        ("foo\nbar|\n\nc", false),
        ("a\nb|\n\nc", false),
        ("a\n```|\n\nc", true),
    ] {
        for ending in ["\n", "\r\n"] {
            let styled = |text: &str| text.replace('\n', ending);
            for is_backward in [false, true] {
                for is_pasted in [false, true] {
                    let mut rt = open(&styled(before));
                    if is_short {
                        shorten(&mut rt);
                    }
                    let end = page(&rt).caret() as usize;
                    let (anchor, caret) = if is_backward { (end, 0) } else { (0, end) };
                    select(&mut rt, anchor, caret);
                    if is_pasted {
                        rt.paste("```");
                        settle(&mut rt);
                    } else {
                        commit(&mut rt, "```");
                    }
                    press(&mut rt, Key::Enter);
                    assert_eq!(shown(&rt), styled("```\n|\n```\n\nc"), "{before:?}");
                }
            }
        }
    }
}

#[test]
fn backspace_to_the_line_above_makes_no_fence_there_a_new_one() {
    // With the last backtick the line above is text, and Backspace takes that too.
    for ending in ["\n", "\r\n"] {
        let styled = |text: &str| text.replace('\n', ending);
        let mut rt = open(&styled("```b`\n``|\n\nc"));
        press_all(&mut rt, "`a`");
        while !shown(&rt).starts_with("```b|") {
            press(&mut rt, Key::Backspace);
        }
        press(&mut rt, Key::Enter);
        assert_eq!(shown(&rt), styled("```b\n|\nc"));
    }
}

#[test]
fn delete_at_the_end_of_a_new_fence_leaves_it_new() {
    let mut rt = open("``|\nb");
    press_all(&mut rt, "`a`");
    press(&mut rt, Key::Delete);
    assert_eq!(shown(&rt), "```a`|b");
    press_all(&mut rt, "⌫\n");
    assert_eq!(shown(&rt), "```ab\n|\n```");
}

#[test]
fn a_key_that_leaves_the_caret_on_the_line_leaves_the_fence_as_new_or_old_as_it_was() {
    // A backtick at the end makes text of the line while the key is pressed.
    let tab = || (Key::Tab, Mods::default());
    let back = || (Key::Tab, shift());
    let delete = || (Key::Delete, Mods::default());
    for ((key, mods), before, keys, after) in [
        (
            tab(),
            "- z\n- |\n\nc",
            "```a`",
            "- z\n  - ```a\n    |\n    ```\n\nc",
        ),
        (tab(), "- z\n- ```a|\n\nc", "`", "- z\n  - ```a\n|\nc"),
        (
            back(),
            "- z\n  - y\n  - |\n\nc",
            "```a`",
            "- z\n  - y\n- ```a\n  |\n  ```\n\nc",
        ),
        (
            back(),
            "- z\n  - y\n  - ```a|\n\nc",
            "`",
            "- z\n  - y\n- ```a\n|\nc",
        ),
        (delete(), "|\n\nb\n\nc", "```a`", "```ab\n|\n```\n\nc"),
        (delete(), "```a|\n\nb\n\nc", "`", "```ab\n|\nc"),
        (delete(), "|\n\n---\n\nc", "```a`", "```a\n|\n```\n\nc"),
    ] {
        for ending in ["\n", "\r\n"] {
            let styled = |text: &str| text.replace('\n', ending);
            let mut rt = open(&styled(before));
            if keys == "`" {
                spoil(&mut rt);
            } else {
                press_all(&mut rt, keys);
            }
            press_with(&mut rt, key.clone(), mods);
            press_all(&mut rt, "⌫\n");
            assert_eq!(shown(&rt), styled(after), "{key:?} in {before:?}");
        }
    }
}

#[test]
fn an_old_fence_put_right_after_a_key_that_moved_its_line_is_still_old() {
    for (before, keys, after) in [
        (
            "- a\n- ```|\n  x\n  ```\n\nb",
            "→`\n",
            "- a\n  - ```\n    |x\n    ```\n\nb",
        ),
        (
            "- a\n  - ```|\n    x\n    ```\n\nb",
            "←`\n",
            "- a\n- ```\n  |x\n  ```\n\nb",
        ),
    ] {
        let mut rt = open(before);
        shorten(&mut rt);
        press_all(&mut rt, keys);
        assert_eq!(shown(&rt), after, "{keys:?} in {before:?}");
    }
    // Backspace deletes the blank lines or the rule above, and Enter writes an item above.
    for (before, key, after) in [
        (
            "\n\n```|\n\nx\n```\n\nb",
            Key::Backspace,
            "```\n|\nx\n```\n\nb",
        ),
        (
            "a\n\n---\n```|\n\nx\n```\n\nb",
            Key::Backspace,
            "a\n\n```\n|\nx\n```\n\nb",
        ),
        (
            "- ```|\n\n  x\n  ```\n\nb",
            Key::Enter,
            "- \n\n- ```\n|\n  x\n  ```\n\nb",
        ),
    ] {
        let mut rt = open(before);
        shorten(&mut rt);
        press(&mut rt, Key::Home);
        press(&mut rt, key);
        press(&mut rt, Key::End);
        press_all(&mut rt, "`\n");
        assert_eq!(shown(&rt), after, "{before:?}");
    }
    // Text typed in front of what is left of it.
    let mut rt = open("\r~~~|");
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Home);
    press_all(&mut rt, "- ```\n");
    assert_eq!(shown(&rt), "\r- ```~~\r  |");
}

#[test]
fn a_new_fence_stays_new_when_tab_moves_more_lines_with_it() {
    let mut rt = open("- z\n- y\n- |\n\n  x\n\nc");
    press_all(&mut rt, "```a`→⌫\n");
    assert_eq!(
        shown(&rt),
        "- z\n- y\n  - ```a\n    |\n    ```\n\n    x\n\nc"
    );
}

#[test]
fn a_fence_typed_where_the_caret_is_drawn_is_new() {
    // The caret is in the spaces of the last line, and drawn at the end of the line above.
    let mut rt = open_at("a\r- a\r``\r  a", 10);
    press_all(&mut rt, "`\n");
    assert_eq!(shown(&rt), "a\r- a\r```\r|\r```\r  a");
}

#[test]
fn a_fence_pasted_in_an_item_above_other_code_is_new() {
    let mut rt = open("- z|\n  ```js\n  c\n  ```");
    press(&mut rt, Key::Backspace);
    rt.paste("```");
    settle(&mut rt);
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "- ```\n  |\n  ```\n  ```js\n  c\n  ```");
}

#[test]
fn delete_that_takes_the_caret_to_code_of_the_file_adds_no_end() {
    // What was typed on the row is gone, or is text.
    for (before, keys) in [
        ("a\n\n|\n```js\nc", "```⌫⌫⌫"),
        ("|\n\n```js\nc", "```⌫⌫⌫"),
        ("|\n\n```js\n\nc", "```⌫⌫⌫"),
        ("|\n\n```js\nc", "```a`"),
        ("|\n\n```js", "```a`"),
    ] {
        let mut rt = open(before);
        press_all(&mut rt, keys);
        press(&mut rt, Key::Delete);
        let fences = text(&rt).matches("```").count();
        press(&mut rt, Key::Enter);
        assert_eq!(text(&rt).matches("```").count(), fences, "{:?}", shown(&rt));
    }
}

#[test]
fn backspace_into_an_old_fence_leaves_it_old() {
    goes("> ```\n\n|", "```⌫⌫⌫⌫\n", "> ```\n> |\n\n");
}

#[test]
fn enter_on_a_fence_of_the_file_adds_no_end() {
    goes("```|\na\n\nb", "\n", "```\n|a\n\nb");
    goes("```|", "\n", "```\n|");
    goes("```|\na", "rust\n", "```rust\n|a");
    goes("```|\n```", "\n", "```\n|\n```");
    // It was a fence before the last character was typed again.
    for (before, after) in [
        ("```|\na", "```\n|a"),
        ("```|\n\n```\n\nb", "```\n|\n```\n\nb"),
    ] {
        let mut rt = open(before);
        shorten(&mut rt);
        press_all(&mut rt, "`\n");
        assert_eq!(shown(&rt), after);
    }
    // What was deleted before it is not a fence that was typed.
    goes("x|```\na", "⌫\n", "```\n|a");
}

#[test]
fn code_that_ends_right_below_gets_no_second_end() {
    goes("``|\n```", "`\n", "```\n|\n```");
}

#[test]
fn an_end_typed_by_hand_takes_the_place_of_the_one_there() {
    for below in [
        "\n\nb\n\n# c",
        "\n\n| b |\n|---|",
        "\n\n```\nb\n```",
        "\n\n```js\nb\n```",
        "\n\n```\nb",
        "",
    ] {
        for fence in ["```", "~~~~"] {
            let keys = format!("{fence}\nx\n{fence}");
            let after = format!("{fence}\nx\n{fence}|{below}");
            goes(&format!("|{below}"), &keys, &after);
        }
    }
    goes("- |\r\n- b", "```\n```", "- ```\r\n  ```|\r\n- b");
    goes("> |\n\nb", "```\nx\n```", "> ```\n> x\n> ```|\n\nb");
    // Also in a block of the file.
    goes("```\na|\n```\n\nb", "\n```", "```\na\n```|\n\nb");
}

#[test]
fn what_is_typed_behind_an_end_typed_by_hand_goes_on_its_line() {
    goes("|\n\nb", "```\nx\n`````", "```\nx\n`````|\n\nb");
    goes("|\n\nb", "```\nx\n```a⌫", "```\nx\n```|\n\nb");
    // Too short for an end.
    goes("|\n\nb", "````\n```", "````\n```|\n````\n\nb");
}

#[test]
fn text_goes_on_below_code_that_was_ended_by_hand() {
    // As below code without an end that gets one.
    for before in ["|", "|\n\nb"] {
        let below = &before[1..];
        goes(
            before,
            "```\nx\n```\ny",
            &format!("```\nx\n```\n\ny|{below}"),
        );
    }
    goes("```\nx\n|", "```\ny", "```\nx\n```\n\ny|");
}

#[test]
fn an_undo_brings_back_the_line_of_the_end_typed_by_hand() {
    let mut rt = open("|\n\nb");
    press_all(&mut rt, "```\nx\n``");
    let typed = shown(&rt);
    assert_eq!(typed, "```\nx\n``|\n```\n\nb");
    press_all(&mut rt, "`");
    assert_eq!(shown(&rt), "```\nx\n```|\n\nb");
    for _ in 0..2 {
        hit(&mut rt, 'z');
        assert_eq!(shown(&rt), typed);
        hit(&mut rt, 'y');
        assert_eq!(shown(&rt), "```\nx\n```|\n\nb");
    }
}

#[test]
fn an_input_method_and_a_paste_end_the_code_too() {
    let after = "```\nx\n```|\n\nb";
    let mut rt = open("```\nx\n|\n```\n\nb");
    commit(&mut rt, "```");
    assert_eq!(shown(&rt), after);

    for pasted in ["`````", "```\n", "```\r\n"] {
        let mut rt = open("```\nx\n|\n```\n\nb");
        rt.paste(pasted);
        settle(&mut rt);
        assert_eq!(shown(&rt), after, "{pasted:?}");
        hit(&mut rt, 'z');
        assert_eq!(shown(&rt), "```\nx\n|\n```\n\nb");
    }
}

#[test]
fn a_fence_the_caret_came_back_to_is_an_old_one() {
    for away in [Key::Left, Key::Right, Key::Up, Key::Down] {
        let mut rt = open("a\n\n|\n\nb");
        press_all(&mut rt, "```");
        let typed = shown(&rt);
        press(&mut rt, away.clone());
        assert_ne!(shown(&rt), typed, "{away:?} leaves the line");
        put_caret(&mut rt, 6);
        assert_eq!(shown(&rt), typed);
        press(&mut rt, Key::Enter);
        assert_eq!(shown(&rt), "a\n\n```\n|\nb");
    }
}

#[test]
fn a_selection_that_left_the_line_makes_the_fence_an_old_one() {
    let mut rt = open("|\n\nb");
    press_all(&mut rt, "```");
    press_with(&mut rt, Key::Down, shift());
    press_with(&mut rt, Key::Up, shift());
    press(&mut rt, Key::Enter);
    assert!(!text(&rt)[3..].contains("```"), "{:?}", shown(&rt));
}

#[test]
fn a_fence_that_an_input_method_wrote_is_a_new_one() {
    for parts in [&["```"][..], &["``", "`"], &["```", "日本"]] {
        let mut rt = open("|\n\na");
        for part in parts {
            commit(&mut rt, part);
        }
        press(&mut rt, Key::Enter);
        let line = parts.concat();
        assert_eq!(shown(&rt), format!("{line}\n|\n```\n\na"));
    }
}

#[test]
fn a_fence_pasted_with_more_lines_is_an_old_one() {
    let mut rt = open("|\n\nb");
    rt.paste("a\n\n```");
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\n\n```|\n\nb");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "a\n\n```\n|\nb");
}

#[test]
fn the_end_goes_with_the_line_break_in_one_undo() {
    for before in ["|", "|\n\na\n", "- |\n- b", "> |\r\n"] {
        let mut rt = open(before);
        press_all(&mut rt, "```rust");
        let typed = shown(&rt);
        press(&mut rt, Key::Enter);
        let ended = shown(&rt);
        for _ in 0..2 {
            hit(&mut rt, 'z');
            assert_eq!(shown(&rt), typed);
            assert_focused(&rt, before);
            hit(&mut rt, 'y');
            assert_eq!(shown(&rt), ended);
        }
        // The line did not change, so Enter does the same again.
        hit(&mut rt, 'z');
        press(&mut rt, Key::Enter);
        assert_eq!(shown(&rt), ended);
        hit(&mut rt, 'z');
        hit(&mut rt, 'z');
        assert_eq!(shown(&rt), before);
        press_all(&mut rt, "```rust\n");
        assert_eq!(shown(&rt), ended, "typed again it is new again");
    }
}

#[test]
fn a_fence_that_an_undo_or_redo_brought_back_is_an_old_one() {
    // Undone and redone.
    let mut rt = open("|\n\na");
    press_all(&mut rt, "```");
    hit(&mut rt, 'z');
    hit(&mut rt, 'y');
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```\n|\na");
    // Deleted and back.
    let mut rt = open("|\n\na");
    press_all(&mut rt, "```⌫⌫⌫");
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "```|\n\na");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```\n|\na");
    // Changed.
    let mut rt = open("|\n\na");
    press_all(&mut rt, "```");
    pause(&mut rt);
    press_all(&mut rt, "rust");
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "```|\n\na");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```\n|\na");
}

#[test]
fn a_fence_that_a_reload_changed_is_an_old_one() {
    let (file, _) = files("fence", b"\n\na\n");
    let mut rt = editing(&file);
    put_caret(&mut rt, 0);
    press_all(&mut rt, "```");
    rt.update(|s, _| {
        let loaded = crate::files::Loaded {
            text: "```\n\na\n".into(),
            has_bom: false,
            items: Vec::new(),
        };
        s.reload_shown(loaded);
    });
    settle(&mut rt);
    assert_eq!(shown(&rt), "```|\n\na\n");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```\n|\na\n");
}

#[test]
fn backspace_on_the_empty_line_deletes_the_code() {
    goes("a|\n\nb", "\n```\n⌫", "a\n\n|\n\nb");
    goes("|", "```\n⌫", "|");
}

#[test]
fn the_blocks_below_are_in_place_at_once() {
    let mut rt = open(&format!("|\n\n{}", "b\n\n".repeat(60)));
    press_all(&mut rt, "```");
    let enter = KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    };
    rt.key(enter);
    rt.frame(1.0 / 120.0);
    let below = field_rect(&rt, 1);
    settle(&mut rt);
    assert_eq!(below, field_rect(&rt, 1), "all of the page was code");
}
