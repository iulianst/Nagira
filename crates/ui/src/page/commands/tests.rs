use nagira_core::BlockId;
use nagira_markdown::edit::{BlockType, Format};
use rune::{Ime, Key, Runtime};

use super::super::keys::tests::press;
use super::super::tests::{assert_focused, open, open_at, page, put_caret, rect_of, shown, text};
use super::super::{Selected, Where};
use crate::State;
use crate::commands::Command;
use crate::edit_tests::{hit, typed};
use crate::tests::helpers::{primary, settle};

const BOLD: Command = Command::Text(Format::Strong);
const ITALIC: Command = Command::Text(Format::Emphasis);

/// The page of `text`, with what is between `[` and `|` selected, either first.
fn open_selected(text: &str) -> Runtime<State> {
    let mut rt = open(&text.replacen('[', "", 1));
    let (anchor, caret) = (text.find('['), text.find('|'));
    let (anchor, caret) = anchor.zip(caret).expect("a selection");
    let anchor = (anchor - usize::from(caret < anchor)) as u32;
    rt.update(move |s: &mut State, _| {
        let text = s.doc.as_ref().expect("the document").text();
        let page = s.page.as_mut().expect("the page");
        let caret = page.caret();
        page.select(text, Selected { anchor, caret });
    });
    settle(&mut rt);
    rt
}

pub(in crate::page) fn run(rt: &mut Runtime<State>, command: Command) {
    rt.update(move |s: &mut State, tx| command.run(s, tx));
    settle(rt);
}

pub(super) fn is_on(rt: &Runtime<State>, command: Command) -> bool {
    page(rt).state_of(text(rt), command).is_on
}

pub(in crate::page) fn can_apply(rt: &Runtime<State>, command: Command) -> bool {
    page(rt).state_of(text(rt), command).can_apply
}

/// The text with `[` where the selection was started and `|` at the caret.
fn selected(rt: &Runtime<State>) -> String {
    let Selected { anchor, caret } = page(rt).ends();
    let mut shown = text(rt).to_owned();
    let (first, last) = if anchor <= caret {
        ((anchor, '['), (caret, '|'))
    } else {
        ((caret, '|'), (anchor, '['))
    };
    shown.insert(last.0 as usize, last.1);
    shown.insert(first.0 as usize, first.1);
    shown
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for letter in text.chars() {
        hit(rt, typed(&letter.to_string()));
        settle(rt);
    }
}

#[test]
fn a_command_keeps_what_is_selected() {
    let mut rt = open_selected("one [two| three\n");
    run(&mut rt, BOLD);
    assert_eq!(selected(&rt), "one **[two|** three\n");
    assert!(is_on(&rt, BOLD));
    run(&mut rt, ITALIC);
    assert_eq!(selected(&rt), "one ***[two|*** three\n");
    run(&mut rt, BOLD);
    assert_eq!(selected(&rt), "one *[two|* three\n");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(selected(&rt), "one ***[two|*** three\n");
}

#[test]
fn a_backward_selection_over_blocks_stays_so() {
    let mut rt = open_selected("a|b\n\nc[d\n");
    run(&mut rt, BOLD);
    assert_eq!(selected(&rt), "a**|b**\n\n**c[**d\n");
    assert_eq!(page(&rt).active.place, Where::Piece(0));
    run(&mut rt, BOLD);
    assert_eq!(selected(&rt), "a|b\n\nc[d\n");
}

#[test]
fn without_a_selection_the_word_changes_and_the_caret_stays_in_it() {
    let mut rt = open("one tw|o three\n");
    run(&mut rt, BOLD);
    assert_eq!(shown(&rt), "one **tw|o** three\n");
    run(&mut rt, BOLD);
    assert_eq!(shown(&rt), "one tw|o three\n");
}

#[test]
fn beside_a_word_the_text_typed_next_changes() {
    let mut rt = open("one |\n");
    assert!(!is_on(&rt, BOLD));
    run(&mut rt, BOLD);
    assert_eq!(text(&rt), "one \n", "nothing is written yet");
    assert!(is_on(&rt, BOLD));
    type_text(&mut rt, "ab");
    assert_eq!(shown(&rt), "one **ab|**\n");
    run(&mut rt, BOLD);
    assert!(!is_on(&rt, BOLD));
    type_text(&mut rt, " c");
    assert_eq!(shown(&rt), "one **ab** c|\n");
}

#[test]
fn a_moved_caret_forgets_the_format_for_the_text_typed_next() {
    let mut rt = open("one |\n");
    run(&mut rt, BOLD);
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    assert!(!is_on(&rt, BOLD));
    type_text(&mut rt, "a");
    assert_eq!(shown(&rt), "one a|\n");
}

#[test]
fn an_empty_row_takes_a_format_and_a_heading() {
    // Rows that are written, and one that is not.
    for source in ["a\n\n|\n\nb\n", "|", "a\n\n|"] {
        let mut rt = open(source);
        run(&mut rt, BOLD);
        assert!(is_on(&rt, BOLD), "{source:?}");
        type_text(&mut rt, "x");
        assert_eq!(shown(&rt), source.replace('|', "**x|**"), "{source:?}");

        let mut rt = open(source);
        run(&mut rt, Command::Block(BlockType::Heading(2)));
        type_text(&mut rt, "x");
        assert_eq!(shown(&rt), source.replace('|', "## x|"), "{source:?}");
    }
}

#[test]
fn a_new_row_after_enter_takes_a_format_and_a_heading() {
    let mut rt = open("_a_ b|\n");
    press(&mut rt, Key::Enter);
    assert!(is_on(&rt, Command::Block(BlockType::Paragraph)));
    assert!(!can_apply(&rt, Command::Block(BlockType::Paragraph)));
    run(&mut rt, ITALIC);
    assert!(is_on(&rt, ITALIC));
    type_text(&mut rt, "x");
    assert_eq!(shown(&rt), "_a_ b\n\n_x|_\n");

    let mut rt = open("a|\n");
    press(&mut rt, Key::Enter);
    run(&mut rt, Command::Block(BlockType::Heading(1)));
    assert_eq!(shown(&rt), "a\n\n# |\n");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), "a\n");
}

#[test]
fn the_row_below_a_table_takes_a_format() {
    let table = "| a |\n|---|\n| b |\n";
    let mut rt = open(&format!("|{table}\nend\n"));
    for _ in 0..2 {
        press(&mut rt, Key::Enter);
    }
    assert_eq!(page(&rt).active.place, Where::Below(0));
    run(&mut rt, BOLD);
    type_text(&mut rt, "x");
    assert_eq!(shown(&rt), format!("{table}\n**x|**\n\nend\n"));
}

#[test]
fn a_command_changes_nothing_where_it_is_greyed() {
    let source = "```\nab|c\n```\n";
    let mut rt = open(source);
    for command in Command::TEXT {
        assert!(!can_apply(&rt, command), "{command:?}");
    }
    run(&mut rt, BOLD);
    assert_eq!(shown(&rt), source);

    let source = "| a |\n|---|\n\n[---|\n";
    let mut rt = open("| a |\n|---|\n\n---|\n");
    let before = shown(&rt);
    run(&mut rt, BOLD);
    assert_eq!(shown(&rt), before, "{source}");
}

#[test]
fn a_heading_command_changes_the_blocks_that_are_selected() {
    let mut rt = open_selected("a[b\n\n- c\n\nd|e\n");
    run(&mut rt, Command::Block(BlockType::Heading(2)));
    assert_eq!(selected(&rt), "## a[b\n\n- ## c\n\n## d|e\n");
    assert!(is_on(&rt, Command::Block(BlockType::Heading(2))));
    assert_eq!(
        page(&rt).type_of_block(text(&rt)),
        Some(BlockType::Heading(2))
    );
}

#[test]
fn each_command_is_one_step_of_its_own() {
    let mut rt = open("on|e\n");
    type_text(&mut rt, "x");
    run(&mut rt, BOLD);
    run(&mut rt, Command::Block(BlockType::Heading(1)));
    type_text(&mut rt, "y");
    assert_eq!(shown(&rt), "# **onxy|e**\n");
    for expected in ["# **onx|e**\n", "**onx|e**\n", "onx|e\n", "on|e\n"] {
        hit(&mut rt, primary('z'));
        settle(&mut rt);
        assert_eq!(shown(&rt), expected);
    }
}

#[test]
fn select_all_and_bold_leaves_the_page_where_it_is() {
    let source = "Some words.\n\n".repeat(400);
    let mut rt = open(&format!("|{source}"));
    hit(&mut rt, primary('a'));
    settle(&mut rt);
    let before = rt.state.scroll_y;
    run(&mut rt, BOLD);
    assert_eq!(text(&rt), "**Some words.**\n\n".repeat(400));
    // Less than a line: the first rows get other heights.
    assert!((rt.state.scroll_y - before).abs() < 2.0);
    run(&mut rt, BOLD);
    assert_eq!(text(&rt), source);
}

#[test]
fn the_command_opens_the_tag() {
    let lines = |name: &str, caret: usize| {
        let line = |at| format!("{}line {at}\n", if at == caret { "|" } else { "" });
        let code: String = (0..300).map(line).collect();
        format!("a\n\n```{name} {{1}}\n{code}```\n")
    };
    for caret in [0, 60, 250] {
        let mut rt = open(&lines("rust", caret));
        run(&mut rt, Command::Language);
        assert_eq!(selected(&rt), lines("[rust|", 300), "from line {caret}");
        assert_focused(&rt, "in the tag");
        let [_, top, _, height] = rect_of(&rt, &page(&rt).active_key());
        assert!(top >= 0.0 && top + height <= 600.0, "at {top} from {caret}");
        for key in ["j", "s"] {
            press(&mut rt, Key::Text(key.into()));
        }
        press(&mut rt, Key::Enter);
        assert_eq!(shown(&rt), lines("js", 0));
        assert_focused(&rt, "in the code");
    }
}

#[test]
fn the_command_opens_the_tag_from_a_selection_and_while_text_is_composed() {
    let mut rt = open_selected("[a\n\n```rs {1}\nx|yz\n```\n");
    run(&mut rt, Command::Language);
    assert_eq!(selected(&rt), "a\n\n```[rs| {1}\nxyz\n```\n");
    // Again from the open tag.
    press(&mut rt, Key::End);
    run(&mut rt, Command::Language);
    assert_eq!(selected(&rt), "a\n\n```[rs| {1}\nxyz\n```\n");
    assert_eq!(text(&rt), "a\n\n```rs {1}\nxyz\n```\n");

    let mut rt = open("```rs\nx|y\n```\n");
    rt.ime(Ime::Preedit("é".into(), Some((2, 2)), Vec::new()));
    settle(&mut rt);
    run(&mut rt, Command::Language);
    assert_eq!(selected(&rt), "```[rs|\nxéy\n```\n");
}

#[test]
fn the_command_is_greyed_without_a_fence() {
    for source in [
        "    a|b\n",
        "a|b\n",
        "---\na|: b\n---\n",
        "<div>a|</div>\n",
        "| a| |\n|---|\n",
    ] {
        assert!(!can_apply(&open(source), Command::Language), "{source:?}");
    }
    for source in ["```\na|b\n```\n", "> - ~~~ js\n>   a|\n", "```rs|"] {
        assert!(can_apply(&open(source), Command::Language), "{source:?}");
    }
}

#[test]
fn a_list_a_quote_and_code_go_around_and_off_again() {
    for (to, after) in [
        (BlockType::BulletList, "- [a\n\n- b|\n"),
        (BlockType::NumberedList, "1. [a\n\n2. b|\n"),
        (BlockType::TaskList, "- [ ] [a\n\n- [ ] b|\n"),
        (BlockType::Quote, "> [a\n>\n> b|\n"),
        (BlockType::Code, "```\n[a\n\nb|\n```\n"),
    ] {
        let mut rt = open_selected("[a\n\nb|\n");
        run(&mut rt, Command::Block(to));
        assert!(is_on(&rt, Command::Block(to)), "{to:?}");
        assert_eq!(selected(&rt), after, "{to:?}");
        run(&mut rt, Command::Block(to));
        assert_eq!(selected(&rt), "[a\n\nb|\n", "{to:?} off");
    }
}

#[test]
fn an_empty_row_takes_every_type() {
    for (to, after) in [
        (BlockType::BulletList, "a\n\n- x|\n"),
        (BlockType::NumberedList, "a\n\n1. x|\n"),
        (BlockType::TaskList, "a\n\n- [ ] x|\n"),
        (BlockType::Quote, "a\n\n> x|\n"),
        (BlockType::Code, "a\n\n```\nx|\n```\n"),
    ] {
        let mut rt = open("a|\n");
        press(&mut rt, Key::Enter);
        run(&mut rt, Command::Block(to));
        type_text(&mut rt, "x");
        assert_eq!(shown(&rt), after, "{to:?}");
    }
}

#[test]
fn the_quote_button_leaves_the_quote_in_an_empty_row() {
    const QUOTE: Command = Command::Block(BlockType::Quote);
    let mut rt = open("> a|\n");
    press(&mut rt, Key::Enter);
    assert!(is_on(&rt, QUOTE));
    run(&mut rt, QUOTE);
    assert!(!is_on(&rt, QUOTE));
    type_text(&mut rt, "x");
    assert_eq!(shown(&rt), "> a\n\nx|\n");
}

#[test]
fn a_list_is_numbered_again() {
    let mut rt = open("1. a\n2. b\n\ntext\n\n5. c|\n6. d\n");
    assert!(can_apply(&rt, Command::Restart) && can_apply(&rt, Command::Continue));
    run(&mut rt, Command::Continue);
    assert_eq!(shown(&rt), "1. a\n2. b\n\ntext\n\n3. c|\n4. d\n");
    run(&mut rt, Command::Restart);
    assert_eq!(shown(&rt), "1. a\n2. b\n\ntext\n\n1. c|\n2. d\n");
    assert!(!can_apply(&rt, Command::Restart));
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(shown(&rt), "1. a\n2. b\n\ntext\n\n3. c|\n4. d\n");
    put_caret(&mut rt, 13);
    assert!(!can_apply(&rt, Command::Restart));
}

#[test]
fn text_typed_with_another_format_is_a_step_of_its_own() {
    let mut rt = open("|\n");
    type_text(&mut rt, "ab ");
    run(&mut rt, BOLD);
    type_text(&mut rt, "cd");
    assert_eq!(shown(&rt), "ab **cd|**\n");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(shown(&rt), "ab |\n");
}

#[test]
fn many_blocks_that_come_back_do_not_take_the_heights_of_the_code_they_were() {
    let source = "a block\n\n".repeat(200);
    let mut rt = open_at(&source, 0);
    hit(&mut rt, primary('a'));
    run(&mut rt, Command::Block(BlockType::Code));
    let code = page(&rt).ids.clone();
    // The field with the caret keeps its id wherever the caret goes.
    let field = page(&rt).active.id;
    hit(&mut rt, primary('z'));
    assert_eq!(text(&rt), source);
    let is_kept = |id: &&BlockId| **id != field && code.contains(id);
    assert_eq!(page(&rt).ids.iter().find(is_kept), None);
}

#[test]
fn code_typed_beside_a_space_that_a_deletion_left_is_written() {
    for (source, key) in [("**|b c**", Key::Delete), ("**c b|**", Key::Backspace)] {
        let mut rt = open(source);
        press(&mut rt, key);
        run(&mut rt, Command::Text(Format::Code));
        press(&mut rt, Key::Text("x".into()));
        let after = text(&rt);
        assert!(after.contains("`x") || after.contains("x`"), "{after}");
        assert!(after.contains('c'), "{after}");
    }
}
