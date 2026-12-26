//! Headless tests of what Escape brings back in the open tag of code.

use nagira_markdown::edit::BlockType;
use rune::{Key, Mods, Runtime};

use super::tests::{
    LINES, click_tag, clicked, goes, hit, keys, select, select_page, selected, undo_all,
};
use crate::State;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::page::commands::tests::run;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{assert_focused, click_box, open, page, put_caret, rect_of, shown, text};
use crate::tests::helpers::settle;

const TWO: &str = "a|\n\n```rust\nx\n```\n\n```c\ny\n```\n";

#[test]
fn escape_writes_back_what_was_there() {
    let mut rt = clicked(LINES);
    keys(&mut rt, "js⎋");
    assert_eq!(selected(&rt), "a\n\n```rust {1,3}\n|x\n```\n");
    assert_focused(&rt, "after Escape");
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), "a\n\n```js| {1,3}\nx\n```\n");
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), "a\n\n```[rust| {1,3}\nx\n```\n");
    // It is the same tag as before the click.
    keys(&mut rt, "c");
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "a\n\n```rust {1,3}\n|x\n```\n");

    goes("```rust\nab|c\n```\n", "js⎋", "```rust\n|abc\n```\n");
    goes(LINES, "⎋", "a\n\n```rust {1,3}\n|x\n```\n");
    goes(
        "a|\r\n\r\n> - ~~~ rs  \r\n>   x\r\n",
        "js⎋",
        "a\r\n\r\n> - ~~~ rs  \r\n>   |x\r\n",
    );
    // A fence without a line below it has no other place.
    goes("a|\n\n```rs", "js⎋", "a\n\n```rs|");
    goes("a|\n\n```rs", "⎋", "a\n\n```rs|");
    goes("a|\n\n```rs\n```", "js⎋", "a\n\n```rs\n|```");
}

#[test]
fn escape_without_a_change_is_no_step() {
    let mut rt = clicked(LINES);
    press(&mut rt, Key::Escape);
    let doc = rt.state.doc.as_ref().expect("the document");
    assert_eq!(doc.recent(Way::Undo, 1), []);
}

#[test]
fn a_fence_that_was_text_for_a_while_is_a_new_one() {
    for (before, pressed, after) in [
        ("|", "```js`⌫⎋", "```js|"),
        ("|rust\nx", "```js`⌫⎋", "```js|rust\nx"),
        ("|rust\nx", "```js`⌫c⎋", "```jsrust|\nx"),
        ("|rust\nx", "```⌫⌫⌫a ", "a |rust\nx"),
    ] {
        let mut rt = open(before);
        keys(&mut rt, pressed);
        assert_eq!(selected(&rt), after, "{pressed:?} in {before:?}");
    }
    let mut rt = open("|rust\nx");
    keys(&mut rt, "```⌫⌫⌫a ");
    press(&mut rt, Key::Home);
    keys(&mut rt, "```⎋");
    assert_eq!(selected(&rt), "```|a rust\nx");
    // A fence of the file that is the last line of its block.
    let mut rt = clicked("a|\n\n```rs");
    keys(&mut rt, "js");
    press(&mut rt, Key::Home);
    keys(&mut rt, "⌫");
    assert_eq!(selected(&rt), "a\n\n``|js");
    keys(&mut rt, "`⎋");
    assert_eq!(selected(&rt), "a\n\n```|js");
}

#[test]
fn another_fence_on_the_line_does_not_get_the_old_name() {
    let retyped = |rt: &mut Runtime<State>, marks: &str| {
        press(rt, Key::Home);
        keys(rt, "⌫⌫⌫");
        keys(rt, marks);
    };
    // The marks that are left are of the name, and it does not fit the new fence.
    let mut rt = clicked("a|\n\n~~~a`b");
    retyped(&mut rt, "```");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Delete);
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "a\n\n```a|b");
    let mut rt = clicked("a|\n\n```~x");
    retyped(&mut rt, "~~~");
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "a\n\n~~~|x");
    let mut rt = open("|a`b\nx");
    keys(&mut rt, "~~~");
    retyped(&mut rt, "```");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Delete);
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "```a|b\nx");
    // Of the old fence, two marks are left, and they are in the name of the new one.
    let mut rt = clicked("a|\n\n```~~~");
    press(&mut rt, Key::Home);
    keys(&mut rt, "⌫");
    press(&mut rt, Key::Home);
    keys(&mut rt, "~~~⎋");
    assert_eq!(text(&rt), "a\n\n~~~``~~~");
    let mut rt = open("|rust~\nx");
    keys(&mut rt, "```⌫⌫⌫a ");
    press(&mut rt, Key::Home);
    keys(&mut rt, "```⎋");
    assert_eq!(selected(&rt), "```|a rust~\nx");
}

#[test]
fn escape_brings_back_the_right_name() {
    let first = TWO.replacen('|', "", 1);
    let mut rt = open(TWO);
    click_tag(&mut rt, 1);
    keys(&mut rt, "js");
    click_tag(&mut rt, 0);
    hit(&mut rt, 'z');
    keys(&mut rt, "⎋");
    assert_eq!(text(&rt), first);

    let mut rt = clicked(TWO);
    keys(&mut rt, "js⎋");
    hit(&mut rt, 'z');
    hit(&mut rt, 'z');
    keys(&mut rt, "⎋");
    assert_eq!(text(&rt), first);

    // Another tag is open after this.
    let mut rt = clicked("```rust\nx\n```\n\n```c\ny\n```\n\nz|");
    keys(&mut rt, "js");
    let end = text(&rt).find("```c").expect("the second") + 4;
    select(&mut rt, 0, end);
    press(&mut rt, Key::Delete);
    let left = text(&rt).to_owned();
    press(&mut rt, Key::Escape);
    assert_eq!(text(&rt), left);
}

#[test]
fn a_caret_that_was_elsewhere_leaves_nothing_to_bring_back() {
    let mut rt = open("|rust\nxx\nz");
    keys(&mut rt, "```js`");
    press(&mut rt, Key::End);
    for _ in 0..4 {
        press(&mut rt, Key::Right);
    }
    press(&mut rt, Key::End);
    keys(&mut rt, "typed");
    put_caret(&mut rt, 6);
    keys(&mut rt, "⌫");
    assert_eq!(selected(&rt), "```js|rust\nxx\nztyped");
    keys(&mut rt, "⎋");
    assert_eq!(text(&rt), "```jsrust\nxx\nztyped");
}

#[test]
fn a_command_for_blocks_takes_the_code_with_its_name_selected() {
    for (command, after) in [
        (BlockType::Quote, "> a\n\n> ```[rs| {1}\n> x\n> ```\n"),
        (BlockType::BulletList, "> a\n\n- ```[rs| {1}\n  x\n  ```\n"),
        (
            BlockType::NumberedList,
            "> a\n\n1. ```[rs| {1}\n   x\n   ```\n",
        ),
    ] {
        let mut rt = clicked("> a|\n\n```rs {1}\nx\n```\n");
        run(&mut rt, Command::Block(command));
        assert_eq!(selected(&rt), after, "{command:?}");
        keys(&mut rt, "js⎋");
        assert_eq!(text(&rt), after.replace(['[', '|'], ""), "{command:?}");
        undo_all(&mut rt);
        assert_eq!(text(&rt), "> a\n\n```rs {1}\nx\n```\n");
    }
    let mut rt = clicked("a|\n\n```rs\nx\n```\n");
    run(&mut rt, Command::Block(BlockType::Paragraph));
    assert_eq!(text(&rt), "a\n\nx\n");
}

#[test]
fn escape_after_a_change_of_the_block_leaves_the_name() {
    // The fence below takes the place of the one that goes.
    let mut rt = clicked("~~~a\n```b\nx\n```\n~~~\n\nz|");
    keys(&mut rt, "js");
    run(&mut rt, Command::Block(BlockType::Paragraph));
    assert!(text(&rt).starts_with("```b\n"), "{:?}", text(&rt));
    keys(&mut rt, "⎋");
    assert!(text(&rt).starts_with("```b\n"), "{:?}", text(&rt));

    let mut rt = clicked("> ```a\n\n> x```b\n> 1\n\nz|");
    keys(&mut rt, "js");
    let anchor = text(&rt).find("x```b").expect("the text") + 1;
    select(&mut rt, anchor, 7);
    press(&mut rt, Key::Delete);
    let left = text(&rt).to_owned();
    press(&mut rt, Key::Escape);
    assert_eq!(text(&rt), left);
}

#[test]
fn a_box_checked_above_leaves_the_tag_as_it_is() {
    let mut rt = open("- [ ] a\n\n```rust\nab|c\n```\n");
    click_tag(&mut rt, 0);
    keys(&mut rt, "js");
    click_box(&mut rt, 0);
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "- [x] a\n\n```rust\n|abc\n```\n");

    // Also with all of the page selected.
    let mut rt = open("- [ ] a\n\n```rust\nab|c\n```\n");
    click_tag(&mut rt, 0);
    keys(&mut rt, "js");
    select_page(&mut rt);
    click_box(&mut rt, 0);
    keys(&mut rt, "⎋⎋");
    assert_eq!(selected(&rt), "- [x] a\n\n```rust\n|abc\n```\n");
}

#[test]
fn a_new_number_of_the_item_leaves_the_tag_as_it_is() {
    for command in [Command::Restart, Command::Continue] {
        let mut rt = clicked("1. a|\n\nb\n\n5. ```rs {1}\n   x\n   ```\n");
        run(&mut rt, command);
        let start = text(&rt).strip_suffix("rs {1}\n   x\n   ```\n");
        let start = start.expect("the same code").to_owned();
        assert!(!start.contains('5'), "{start:?}");
        assert_eq!(selected(&rt), format!("{start}[rs| {{1}}\n   x\n   ```\n"));
        keys(&mut rt, "js");
        assert_eq!(selected(&rt), format!("{start}js| {{1}}\n   x\n   ```\n"));
        keys(&mut rt, "⎋");
        assert_eq!(selected(&rt), format!("{start}rs {{1}}\n   |x\n   ```\n"));
    }
}

#[test]
fn what_changes_around_the_code_leaves_the_tag_as_it_is() {
    let around = [
        Command::Restart,
        Command::Continue,
        Command::Block(BlockType::Quote),
        Command::Block(BlockType::BulletList),
        Command::Block(BlockType::NumberedList),
        Command::Block(BlockType::TaskList),
    ];
    for ending in ["\n", "\r\n"] {
        for command in around {
            for pressed in ["js⎋", "js\n"] {
                let source = "1. a\n\nb\n\n5. ```rs {1}\n   é\n   xy|z\n   ```\n6. c\n";
                let mut rt = clicked(&source.replace('\n', ending));
                let (typed, last) = pressed.split_at(2);
                keys(&mut rt, typed);
                run(&mut rt, command);
                assert!(shown(&rt).contains("```js| {1}"), "{command:?}");
                keys(&mut rt, last);
                let shown = shown(&rt);
                let name = if last == "\n" { "js" } else { "rs" };
                assert!(
                    shown.contains(&format!("```{name} {{1}}")),
                    "{command:?} {shown:?}"
                );
                assert!(shown.contains("|é"), "{command:?} {shown:?}");
                undo_all(&mut rt);
                assert_eq!(text(&rt), source.replacen('|', "", 1).replace('\n', ending));
            }
        }
    }
    // Tab and Shift+Tab after a fence that was just typed.
    let mut rt = open("- z\n- |b\n  d\n- c\n");
    keys(&mut rt, "```js");
    for mods in [Mods::default(), shift()] {
        press_with(&mut rt, Key::Tab, mods);
        assert!(shown(&rt).contains("```js|b\n"), "{:?}", shown(&rt));
    }
    keys(&mut rt, "⎋");
    assert_eq!(shown(&rt), "- z\n- ```b|\n  d\n- c\n");
}

#[test]
fn a_selection_that_comes_back_leaves_the_old_name() {
    let mut rt = clicked("a|\n\n```rust\nx\n```\n\nb\n");
    keys(&mut rt, "js");
    let [x, y, _, height] = rect_of(&rt, &page(&rt).active_key());
    let from = (x + 5.0, y + height / 2.0);
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    rt.frame(0.0);
    for (x, y) in [(from.0, from.1 + 60.0), from] {
        rt.pointer_move(x, y);
        settle(&mut rt);
    }
    rt.pointer_up(from.0, from.1);
    settle(&mut rt);
    keys(&mut rt, "⎋");
    assert_eq!(shown(&rt), "a\n\n```rust\n|x\n```\n\nb\n");

    let mut rt = clicked("a|\n\n```rust\nx\n```\n\nb\n");
    keys(&mut rt, "js");
    select_page(&mut rt);
    keys(&mut rt, "⎋");
    assert!(text(&rt).contains("```js\n"));
    // Also after more is typed.
    keys(&mut rt, "x");
    assert!(text(&rt).contains("```jsx\n"));
    keys(&mut rt, "⎋");
    assert_eq!(shown(&rt), "a\n\n```rust\n|x\n```\n\nb\n");
}
