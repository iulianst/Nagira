use nagira_core::settings::Accent;
use nagira_i18n::Message;
use nagira_markdown::edit::BlockType;
use rune::{Color, Ime, Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::super::commands::tests::{can_apply, run};
use super::super::keys::tests::{press, press_all, press_with, shift};
use super::super::mouse::tests::selected;
use super::super::selected::Selected;
use super::super::tests::{
    assert_focused, click_at, click_box, open, open_at, page, put_caret, rect_of, shown, text,
};
use super::super::{CellPlace, Page, Where};
use super::{contrast, frame_color};
use crate::commands::Command;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::preferences::accent_color;
use crate::style::theme;
use crate::tests::helpers::{centre, drag, has_text, primary, settle};
use crate::{State, show_mode};

const ONE: &str = "a\n\n```math\nx\n```\n\nb\n";

pub(in crate::page) fn letter(rt: &mut Runtime<State>, new: &str) {
    press(rt, Key::Text(new.to_owned()));
}

pub(in crate::page) fn go(rt: &mut Runtime<State>, way: Way) {
    rt.update(move |s: &mut State, tx| crate::undo::go(s, tx, way));
    settle(rt);
}

pub(in crate::page) fn repeat(rt: &mut Runtime<State>, key: Key) {
    rt.repeat_key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

pub(in crate::page) fn place(rt: &Runtime<State>) -> Where {
    page(rt).active.place
}

/// Where the row of a piece is drawn.
pub(super) fn row(rt: &Runtime<State>, piece: usize) -> [f32; 4] {
    rect_of(rt, &rt.state.page_row_key(page(rt).ids[piece]))
}

#[test]
fn each_key_on_the_frame() {
    // A table takes the place of the block, to compare with.
    for (above, prefix, table) in [
        ("", "", "| x |\n|---|"),
        ("", "> ", "> | x |\n> |---|"),
        ("", "  ", "  | x |\n  |---|"),
    ] {
        let first = if prefix == "  " { "- " } else { prefix };
        let blank = prefix.trim_end();
        let source = format!(
            "{above}{first}a\n{blank}\n{prefix}```math\n{prefix}x\n{prefix}```\n{blank}\n{prefix}b\n"
        );
        let with_table = format!("{first}a\n{blank}\n{table}\n{blank}\n{prefix}b\n");
        let a = first.len() as u32;
        let mut rt = open_at(&source, a);
        press(&mut rt, Key::Down);
        assert_eq!(place(&rt), Where::On(1), "{source:?}");
        assert_focused(&rt, "on the block");
        press(&mut rt, Key::Down);
        assert_eq!(place(&rt), Where::Piece(2), "{source:?}");
        press(&mut rt, Key::Home);
        for key in [Key::Backspace, Key::Up, Key::Left] {
            press(&mut rt, key.clone());
            assert_eq!(place(&rt), Where::On(1), "{key:?} in {source:?}");
            assert_eq!(text(&rt), source, "{key:?}");
            press(&mut rt, Key::Right);
            assert_eq!(place(&rt), Where::Piece(2), "{key:?} in {source:?}");
        }
        press(&mut rt, Key::Left);
        press(&mut rt, Key::Up);
        assert_eq!(place(&rt), Where::Piece(0));
        press(&mut rt, Key::End);
        for key in [Key::Delete, Key::Right] {
            press(&mut rt, key.clone());
            assert_eq!(place(&rt), Where::On(1), "{key:?} in {source:?}");
            assert_eq!(text(&rt), source, "{key:?}");
            press(&mut rt, Key::Left);
        }
        // What does nothing.
        let block = page(&rt).split.pieces[1].content.start;
        put_caret(&mut rt, block);
        for (key, mods) in [
            (Key::Enter, shift()),
            (Key::Tab, Mods::default()),
            (Key::Tab, shift()),
        ] {
            press_with(&mut rt, key.clone(), mods);
            assert_eq!(text(&rt), source, "{key:?} {mods:?}");
            assert_eq!(place(&rt), Where::On(1), "{key:?} {mods:?}");
        }
        for key in [Key::Backspace, Key::Delete] {
            press(&mut rt, key);
            let left = shown(&rt);
            let mut other = open_at(&with_table, 0);
            other.update(|s: &mut State, _| {
                s.on_page(|page, doc| {
                    let bounds = page.bounds(doc.text(), 1).expect("the table");
                    page.select(
                        doc.text(),
                        Selected {
                            anchor: bounds.start,
                            caret: bounds.end,
                        },
                    );
                });
            });
            settle(&mut other);
            press(&mut other, Key::Delete);
            assert_eq!(left, shown(&other), "{source:?}");
            go(&mut rt, Way::Undo);
            assert_eq!(text(&rt), source);
            assert_eq!(place(&rt), Where::On(1), "after Undo");
        }
        letter(&mut rt, "c");
        let typed = source.replace(
            &format!("{prefix}```\n{blank}\n"),
            &format!("{prefix}```\n{blank}\n{prefix}c\n{blank}\n"),
        );
        assert_eq!(text(&rt), typed);
        assert_eq!(place(&rt), Where::Piece(2));
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), source);
        assert_eq!(place(&rt), Where::On(1), "after Undo");
    }
}

/// No line of a fence is drawn, and the word `math` only as the tag of a block without a formula.
fn assert_no_fence(rt: &Runtime<State>, what: &str) {
    for shown in ["```", "~~~", "math"] {
        let elements = rt.elements();
        let found = elements.iter().find(|e| {
            let text = e.text.as_deref().unwrap_or_default();
            e.path.contains("/doc/") && !e.path.contains("/tag-") && text.contains(shown)
        });
        assert!(found.is_none(), "{shown:?} shows {what}: {found:?}");
    }
}

#[test]
fn no_fence_shows() {
    for source in [
        ONE,
        "```math\nx\n```\n",
        "```math\n```\n",
        "a\n\n~~~~ math x\nx\n\n\ny\n~~~~\n",
        "> a\n>\n> ```math\n> x\n> ```\n",
        "- a\n\n  ```math\n  x\n  ```\n\n  b\n",
    ] {
        let count = nagira_markdown::split(source).pieces.len();
        let mut rt = open_at(source, 0);
        for caret in 0..=source.len() as u32 {
            put_caret(&mut rt, caret);
            assert_no_fence(&rt, "at first");
            letter(&mut rt, "z");
            assert_no_fence(&rt, "after a letter");
            go(&mut rt, Way::Undo);
            assert_no_fence(&rt, "after Undo");
            assert_eq!(text(&rt), source);
            for mode in [Mode::Read, Mode::Edit] {
                rt.update(move |s: &mut State, tx| show_mode(s, tx, mode));
                settle(&mut rt);
            }
            assert_no_fence(&rt, "after a change of mode");
            assert_eq!(page(&rt).split.pieces.len(), count);
        }
    }
}

#[test]
fn a_caret_from_inside_the_block_is_on_it() {
    let block = ONE.find("```math").expect("a block")..ONE.find("\n\nb").expect("its end");
    for caret in block {
        let rt = open_at(ONE, caret as u32);
        assert_eq!(place(&rt), Where::On(1), "from {caret}");
        assert_eq!(page(&rt).caret(), page(&rt).split.pieces[1].content.start);
    }
}

#[test]
fn a_held_key_deletes_a_block_only_with_a_new_press() {
    // From the text below and above it, the key stops on the block.
    for (source, key) in [
        ("a\n\n```math\nx\n```\n\nbc|\n", Key::Backspace),
        ("|ab\n\n```math\nx\n```\n\nc\n", Key::Delete),
    ] {
        let mut rt = open(source);
        press(&mut rt, key.clone());
        for _ in 0..8 {
            repeat(&mut rt, key.clone());
        }
        assert!(text(&rt).contains("```math\nx\n```"), "{:?}", text(&rt));
        assert!(matches!(place(&rt), Where::On(_)), "{:?}", place(&rt));
        // A new press deletes it, and goes no further while it is held.
        press(&mut rt, key.clone());
        let left = text(&rt).to_owned();
        assert!(!left.contains("math"), "{left:?}");
        for _ in 0..4 {
            repeat(&mut rt, key.clone());
        }
        assert_eq!(text(&rt), left);
    }
}

#[test]
fn text_of_an_item_goes_above_the_block_that_is_left_in_it() {
    // Code takes the place of the block, to compare with.
    let block = "  ```math\n  x\n  ```\n";
    let code = block.replace("math", "rust");
    let two = format!("- ```math|\n  x\n  ```\n\n{block}");
    for (source, keys) in [
        (format!("- a|\n{block}"), vec![Key::Backspace]),
        (format!("- a|\n\n{block}"), vec![Key::Backspace]),
        (format!("- [ ] a|\n{block}"), vec![Key::Backspace]),
        (
            format!("> - a|\n>\n> {}", block.replace("\n  ", "\n>   ")),
            vec![Key::Backspace],
        ),
        (format!("- a|\n{block}"), vec![Key::Enter]),
        (two, vec![Key::Backspace]),
    ] {
        for more in [
            vec![Key::Text("c".to_owned())],
            vec![Key::Backspace],
            vec![Key::Enter],
            vec![Key::Backspace, Key::Text("c".to_owned())],
        ] {
            let [with_math, with_code] = [&source, &source.replace(block, &code)].map(|source| {
                let mut rt = open(source);
                for key in keys.iter().chain(&more) {
                    press(&mut rt, key.clone());
                }
                text(&rt).to_owned()
            });
            assert!(
                with_math.contains("x\n"),
                "{source:?} {more:?}: {with_math:?}"
            );
            assert_eq!(
                with_math.replace("math", "rust"),
                with_code.replace("math", "rust"),
                "{source:?} {more:?}"
            );
        }
    }
}

#[test]
fn a_held_key_goes_no_further_than_a_selection_with_a_block() {
    let mut rt = open("a\n\n```math|\nx\n```\n\nbcd\n");
    press_with(&mut rt, Key::Down, shift());
    press(&mut rt, Key::Delete);
    let left = text(&rt).to_owned();
    assert!(!left.contains("math") && left.contains("bcd"), "{left:?}");
    repeat(&mut rt, Key::Delete);
    assert_eq!(text(&rt), left);
    press(&mut rt, Key::Delete);
    assert_ne!(text(&rt), left);
}

#[test]
fn a_new_press_goes_on_after_a_block_was_deleted() {
    let mut rt = open("ab\n\n```math\nx\n```|\n\n```math\ny\n```\n\nc\n");
    press(&mut rt, Key::Delete);
    repeat(&mut rt, Key::Delete);
    // An empty row is left, as for a table.
    assert_eq!(text(&rt), "ab\n\n\n\n```math\ny\n```\n\nc\n");
    go(&mut rt, Way::Undo);
    assert_eq!(place(&rt), Where::On(1));
    // Each of them is a step of its own.
    press(&mut rt, Key::Delete);
    let one = text(&rt).to_owned();
    press(&mut rt, Key::Backspace);
    assert_ne!(text(&rt), one);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), one);
}

#[test]
fn a_held_key_goes_on_in_text() {
    let mut rt = open("abcdef|\n");
    press(&mut rt, Key::Backspace);
    for _ in 0..3 {
        repeat(&mut rt, Key::Backspace);
    }
    assert_eq!(shown(&rt), "ab|\n");
}

#[test]
fn down_on_the_last_block_opens_a_row_below() {
    let mut rt = open("a|\n\n```math\nx\n```\n");
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::On(1));
    press(&mut rt, Key::Down);
    letter(&mut rt, "c");
    assert_eq!(shown(&rt), "a\n\n```math\nx\n```\n\nc|");
}

#[test]
fn up_and_down_keep_their_place_across_a_block() {
    let mut rt = open("abcdef|gh\n\n```math\nx\n```\n\nabcdefgh\n");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(shown(&rt), "abcdefgh\n\n```math\nx\n```\n\nabcdef|gh\n");
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    assert_eq!(shown(&rt), "abcdef|gh\n\n```math\nx\n```\n\nabcdefgh\n");
}

#[test]
fn a_language_can_be_typed_that_begins_with_math() {
    let mut rt = open("a\n\n```|\nx\n```\n");
    assert_eq!(place(&rt), Where::Language(1));
    press_all(&mut rt, "mathematica");
    assert_eq!(text(&rt), "a\n\n```mathematica\nx\n```\n");
    assert_eq!(place(&rt), Where::Language(1));
    for _ in 0.."ematica".len() {
        press(&mut rt, Key::Backspace);
    }
    assert_eq!(text(&rt), "a\n\n```math\nx\n```\n");
    assert_eq!(place(&rt), Where::Language(1));
    // Once the caret leaves the line of the language, it is a formula.
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::On(1));
}

#[test]
fn a_block_is_copied_and_cut_whole() {
    let mut rt = open_at(ONE, 12);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    assert_eq!(place(&rt), Where::On(1));
    rt.key(primary('c'));
    settle(&mut rt);
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("```math\nx\n```")
    );
    assert_eq!(text(&rt), ONE);
    rt.key(primary('x'));
    settle(&mut rt);
    assert!(!text(&rt).contains("math"));
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), ONE);
}

#[test]
fn text_of_an_input_method_begins_a_paragraph_below() {
    let mut rt = open_at(ONE, 12);
    rt.ime(Ime::Preedit("か".to_owned(), None, Vec::new()));
    settle(&mut rt);
    rt.ime(Ime::Commit("カ".to_owned()));
    settle(&mut rt);
    assert_eq!(text(&rt), "a\n\n```math\nx\n```\n\nカ\n\nb\n");
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), ONE);
    assert_eq!(place(&rt), Where::On(1));
}

#[test]
fn a_click_goes_on_the_block() {
    let mut rt = open_at(ONE, 0);
    let [x, y, width, height] = row(&rt, 1);
    let middle = centre([x, y, width, height]);
    click_at(&mut rt, middle.0, middle.1);
    assert_eq!(place(&rt), Where::On(1));
    assert_focused(&rt, "after the click");
    // A hand that moves a little selects nothing, or the next letter would take the place of the block.
    rt.frame(2.0);
    drag(&mut rt, middle, (middle.0 + 9.0, middle.1 + 2.0));
    assert!(page(&rt).ends().range().is_empty());
    rt.frame(2.0);
    for _ in 0..3 {
        click_at(&mut rt, middle.0, middle.1);
        assert!(page(&rt).ends().range().is_empty());
        assert_eq!(place(&rt), Where::On(1));
    }
    // From the text above, the whole block is taken.
    rt.frame(2.0);
    let [x, y, ..] = row(&rt, 0);
    drag(&mut rt, (x + 1.0, y + 10.0), middle);
    assert_eq!(selected(&rt), "[a\n\n```math\nx\n```|\n\nb\n");
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
}

#[test]
fn a_drag_in_the_code_below_the_language_selects_nothing() {
    let source = "```math\nxyz\n```\n\nb\n";
    for (from_language, is_backward) in [(false, false), (false, true), (true, false)] {
        let mut rt = open("```mat|\nxyz\n```\n\nb\n");
        letter(&mut rt, "h");
        assert_eq!(place(&rt), Where::Language(0));
        let id = page(&rt).ids[0];
        let [x, y, _, height] = rect_of(&rt, &format!("code-{id}"));
        let (mut start, mut end) = ((x + 1.0, y + height / 2.0), (x + 25.0, y + height / 2.0));
        if from_language {
            let [x, y, ..] = rect_of(&rt, &format!("field-{id}"));
            start = (x + 1.0, y + 5.0);
        }
        if is_backward {
            (start, end) = (end, start);
        }
        drag(&mut rt, start, end);
        assert!(page(&rt).ends().range().is_empty());
        let expected = if from_language {
            Where::Language(0)
        } else {
            Where::On(0)
        };
        assert_eq!(place(&rt), expected);
        assert_eq!(text(&rt), source);
        if !from_language {
            letter(&mut rt, "c");
            assert_eq!(text(&rt), "```math\nxyz\n```\n\nc\n\nb\n");
        }
    }
}

#[test]
fn a_selection_is_made_from_the_block() {
    let mut rt = open_at(ONE, 12);
    press_with(&mut rt, Key::Down, shift());
    assert_eq!(selected(&rt), "a\n\n[```math\nx\n```|\n\nb\n");
    press_with(&mut rt, Key::Up, shift());
    assert_eq!(place(&rt), Where::On(1));
    assert!(page(&rt).ends().range().is_empty());
    press_with(&mut rt, Key::Left, shift());
    assert_eq!(selected(&rt), "a\n\n|```math\nx\n```[\n\nb\n");
    letter(&mut rt, "c");
    assert_eq!(text(&rt), "a\n\nc\n\nb\n");
}

#[test]
fn the_commands_go_around_the_block() {
    for (command, expected) in [
        (BlockType::Quote, "a\n\n> ```math\n> x\n> ```\n\nb\n"),
        (BlockType::BulletList, "a\n\n- ```math\n  x\n  ```\n\nb\n"),
        (
            BlockType::NumberedList,
            "a\n\n1. ```math\n   x\n   ```\n\nb\n",
        ),
    ] {
        let mut rt = open_at(ONE, 12);
        assert!(can_apply(&rt, Command::Block(command)));
        run(&mut rt, Command::Block(command));
        assert_eq!(text(&rt), expected);
        assert_eq!(place(&rt), Where::On(1));
    }
    let rt = open_at(ONE, 12);
    for command in [
        Command::Link,
        Command::Block(BlockType::Paragraph),
        Command::Block(BlockType::Heading(1)),
        Command::Block(BlockType::TaskList),
        Command::Block(BlockType::Code),
    ] {
        assert!(!can_apply(&rt, command), "{command:?}");
    }
}

#[test]
fn a_screen_reader_gets_the_formula() {
    for caret in [0, 12] {
        let rt = open_at(ONE, caret);
        let name = rt.state.localizer.text(Message::Formula);
        let tree = rt.accessibility_tree();
        let mut nodes = tree.nodes.iter().map(|(_, node)| node);
        let node = nodes.find(|node| node.label() == Some(name.as_str()));
        let node = node.expect("the formula");
        assert_eq!(node.description(), Some("x"), "with {caret}");
    }
}

#[test]
fn an_empty_block_is_empty_code() {
    let mut rt = open("a|\n\n```math\n```\n\nb\n");
    let height = row(&rt, 1)[3];
    assert!(height > 20.0, "{height}");
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::On(1));
    assert!(
        (row(&rt, 1)[3] - height).abs() < 0.01,
        "the frame moves nothing"
    );
    assert!(has_text(&rt, "math"), "its tag, as in Read mode");
}

#[test]
fn a_drawn_block_has_no_field() {
    let is_field = |page: &Page| (page.has_field(ONE, 1), page.has_stop(ONE, 1));
    assert_eq!(is_field(page(&open_at(ONE, 0))), (false, true));
}

#[test]
fn the_frame_is_seen_on_the_page() {
    let named = [
        Accent::System,
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
        Accent::Orange,
        Accent::Green,
        Accent::Graphite,
    ];
    for accent in named {
        for dark in [false, true] {
            let t = theme(dark);
            let color = accent_color(accent, dark, Color::WHITE);
            let contrast = contrast(frame_color(color, &t), t.bg);
            assert!(contrast >= 3.0, "{accent:?} dark {dark}: {contrast}");
        }
    }
}

/// The page after the only letter of an item right above a block was deleted.
fn emptied_item() -> Runtime<State> {
    let mut rt = open("- [ ] t\n- a|\n  ```math\n  x\n  ```\n\nb\n");
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "- [ ] t\n- |\n  ```math\n  x\n  ```\n\nb\n");
    rt
}

#[test]
fn the_row_of_an_emptied_item_is_above_the_block_left_in_it() {
    // A rule has no field either.
    for (block, below) in [
        ("  ```math\n  x\n  ```", Where::On(1)),
        ("  ***", Where::Piece(2)),
        (
            "  | t |\n  |---|",
            Where::Cell(CellPlace {
                piece: 1,
                row: 0,
                column: 0,
            }),
        ),
    ] {
        let source = format!("- t\n- a|\n\n{block}\n\nb\n");
        for (key, expected) in [
            (Key::Up, Where::Piece(0)),
            (Key::Left, Where::Piece(0)),
            (Key::Down, below),
            (Key::Right, below),
        ] {
            let mut rt = open(&source);
            press(&mut rt, Key::Backspace);
            assert_eq!(place(&rt), Where::After(1));
            let caret = rect_of(&rt, &rt.state.caret_row_key())[1];
            assert!(
                row(&rt, 0)[1] < caret && caret < row(&rt, 1)[1],
                "{block:?}"
            );
            press(&mut rt, key.clone());
            assert_eq!(place(&rt), expected, "{key:?} above {block:?}");
        }
    }
}

#[test]
fn a_selection_from_an_emptied_item_up_leaves_the_block() {
    for key in [Key::Up, Key::Left] {
        let mut rt = emptied_item();
        press_with(&mut rt, key.clone(), shift());
        press(&mut rt, Key::Delete);
        let left = text(&rt);
        assert!(
            left.ends_with("  ```math\n  x\n  ```\n\nb\n"),
            "{key:?}: {left:?}"
        );
    }
    let mut rt = emptied_item();
    press_with(&mut rt, Key::Down, shift());
    press(&mut rt, Key::Delete);
    assert!(!text(&rt).contains("math"), "{:?}", text(&rt));
}

#[test]
fn a_selection_taken_back_to_an_emptied_item_leaves_the_block() {
    for below in ["", "\nb\n"] {
        for (there, back) in [(Key::Up, Key::Down), (Key::Left, Key::Right)] {
            let mut rt = open(&format!("- p\n- a|\n  ```math\n  x\n  ```\n{below}"));
            press(&mut rt, Key::Backspace);
            press_with(&mut rt, there.clone(), shift());
            press_with(&mut rt, back.clone(), shift());
            letter(&mut rt, "c");
            let left = text(&rt);
            assert!(
                left.contains("  ```math\n  x\n  ```\n"),
                "{there:?}, {back:?}: {left:?}"
            );
            assert!(
                left.starts_with("- p\n- ") && left.ends_with(below),
                "{there:?}, {back:?}: {left:?}"
            );
        }
    }
}

#[test]
fn a_task_box_keeps_what_an_emptied_item_needs() {
    let mut rt = emptied_item();
    click_box(&mut rt, 0);
    // Backspace takes the marker, and not only the space of it.
    press(&mut rt, Key::Backspace);
    assert_eq!(shown(&rt), "- [x] t\n\n|\n```math\nx\n```\n\nb\n");
    // The blank line above the rule comes back with the text, or the dashes would make a heading of it.
    let mut rt = open("- [ ] t\n- a|\n\n  ---\n");
    press(&mut rt, Key::Backspace);
    click_box(&mut rt, 0);
    letter(&mut rt, "c");
    assert_eq!(shown(&rt), "- [x] t\n- c|\n\n  ---\n");
}

#[test]
fn no_command_in_an_emptied_item_makes_text_of_the_formula() {
    let rt = emptied_item();
    for command in [BlockType::Paragraph, BlockType::Code] {
        assert!(!can_apply(&rt, Command::Block(command)), "{command:?}");
    }
    assert!(can_apply(&rt, Command::Block(BlockType::Quote)));
    assert_eq!(page(&rt).type_of_block(text(&rt)), None);
}

#[test]
fn no_command_makes_text_of_a_formula_whose_language_has_the_caret() {
    let mut rt = open("a\n\n```mat|\nx\n```\n");
    letter(&mut rt, "h");
    assert_eq!(place(&rt), Where::Language(1));
    for command in [BlockType::Paragraph, BlockType::Code] {
        assert!(!can_apply(&rt, Command::Block(command)), "{command:?}");
    }
    assert!(can_apply(&rt, Command::Block(BlockType::Quote)));
}

#[test]
fn no_command_makes_text_of_a_formula_that_is_selected() {
    for (caret, key) in [(12, Key::Down), (12, Key::Up), (0, Key::Down)] {
        let mut rt = open_at(ONE, caret);
        press_with(&mut rt, key, shift());
        run(&mut rt, Command::Block(BlockType::Paragraph));
        assert_eq!(text(&rt), ONE);
        // Code is written around it, as around a table.
        run(&mut rt, Command::Block(BlockType::Code));
        assert!(text(&rt).contains("````\n"), "{:?}", text(&rt));
        run(&mut rt, Command::Block(BlockType::Code));
        assert_eq!(text(&rt), ONE);
    }
}
