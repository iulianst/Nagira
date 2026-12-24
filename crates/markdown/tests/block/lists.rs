//! Making the items of lists of blocks.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::BlockType::{
    self, BulletList, Code, NumberedList, Paragraph, Quote, TaskList,
};
use nagira_markdown::edit::{Kept, block_state, set_block, set_block_on_row};
use nagira_markdown::split;

use crate::command::{does_nothing, makes};

#[test]
fn a_block_becomes_an_item() {
    makes(BulletList, "«a»\n", "- «a»\n");
    makes(NumberedList, "«a»\n", "1. «a»\n");
    makes(TaskList, "«a»\n", "- [ ] «a»\n");
    makes(BulletList, "«a\nb»\n", "- «a\n  b»\n");
    makes(NumberedList, "«a\n\nb»\n", "1. «a\n\n2. b»\n");
    makes(BulletList, "  «a»\n", "- «a»\n");
    makes(BulletList, "> «a»\n> # b\n", "> - «a»\n> # b\n");
    makes(TaskList, "> «a»\n", "> - [ ] «a»\n");
    makes(BulletList, "- > «a»\n", "- > - «a»\n");
}

#[test]
fn a_heading_loses_its_marker() {
    makes(BulletList, "# «a» #\n", "- «a»\n");
    makes(NumberedList, "«a\nb»\n===\nc\n", "1. «a\n   b»\n\nc\n");
    makes(TaskList, "- # «a»\n", "- [ ] «a»\n");
    // An item has its marker, and its text can be a heading.
    makes(NumberedList, "- # «a»\n", "1. # «a»\n");
}

#[test]
fn each_kind_to_each_other() {
    makes(NumberedList, "- «a\n- b»\n", "1. «a\n2. b»\n");
    makes(TaskList, "- «a\n- b»\n", "- [ ] «a\n- [ ] b»\n");
    makes(BulletList, "3. «a\n4. b»\n", "- «a\n- b»\n");
    makes(TaskList, "3. «a»\n", "3. [ ] «a»\n");
    makes(BulletList, "- [x] «a»\n", "- «a»\n");
    makes(NumberedList, "- [ ] «a»\n", "1. «a»\n");
    makes(NumberedList, "3. [ ] «a»\n", "3. «a»\n");
    // The box of a task that is there stays as it is.
    makes(TaskList, "- [x] «a\n- b»\n", "- [x] «a\n- [ ] b»\n");
}

#[test]
fn items_of_the_kind_lose_their_marker() {
    makes(BulletList, "- «a»\n", "«a»\n");
    makes(NumberedList, "1. «a\n2. b»\n3. c\n", "«a\n\nb»\n\n3. c\n");
    makes(TaskList, "- [ ] «a\n- [x] b»\n", "«a\n\nb»\n");
    makes(BulletList, "- a\n\n  «b»\n", "a\n\n«b»\n");
    makes(BulletList, "- «a»\n  - b\n", "«a»\n- b\n");
    makes(BulletList, "- a\n  - «b»\n", "- a\n\n  «b»\n");
    makes(BulletList, "- # «a»\n- b\n", "# «a»\n- b\n");
    // Another kind of item is made one of them first.
    makes(BulletList, "- «a\n1. b»\n", "- «a\n- b»\n");
}

#[test]
fn what_is_nested_stays_in_its_item() {
    makes(
        NumberedList,
        "- «a»\n  - b\n\n  c\n",
        "1. «a»\n   - b\n\n   c\n",
    );
    makes(BulletList, "10. «a»\n    - b\n", "- «a»\n  - b\n");
    makes(
        NumberedList,
        "- «a\n  - b\n- c»\n",
        "1. «a\n   1. b\n2. c»\n",
    );
    makes(
        NumberedList,
        "- «a\n  - b\n    - c\n  - d»\n",
        "1. «a\n   1. b\n      1. c\n   2. d»\n",
    );
    // A tab after the marker stays, and is as wide as before.
    makes(NumberedList, "-\t«a»\n\n    b\n", "1.\t«a»\n\n    b\n");
    makes(TaskList, "- «a»\n  b\n", "- [ ] «a»\n  b\n");
}

#[test]
fn from_a_nested_item_to_an_outer_one() {
    makes(NumberedList, "- x\n  - «a\n- b»\n", "- x\n  1. «a\n1. b»\n");
    makes(BulletList, "- x\n  - «a\n- b»\n", "- x\n\n  «a\n\nb»\n");
}

#[test]
fn new_items_go_on_with_the_list_above() {
    makes(
        NumberedList,
        "1. x\n2. y\n\n«a»\n",
        "1. x\n2. y\n\n3. «a»\n",
    );
    makes(NumberedList, "1) x\n- «a»\n", "1) x\n2) «a»\n");
    makes(NumberedList, "1. x\n1. y\n- «a»\n", "1. x\n1. y\n1. «a»\n");
    makes(NumberedList, "- x\n- «a»\n- b\n", "- x\n1. «a»\n- b\n");
    makes(NumberedList, "1. x\n   - «a»\n", "1. x\n   1. «a»\n");
    makes(BulletList, "* x\n\nb\n\n«a»\n", "* x\n\nb\n\n* «a»\n");
    makes(BulletList, "«a»\n\nb\n\n+ x\n", "+ «a»\n\nb\n\n+ x\n");
    makes(NumberedList, "«a»\n\nb\n\n4) x\n", "1) «a»\n\nb\n\n4) x\n");
    // Items that are there keep their number.
    makes(NumberedList, "- «a\n5. b\n- c»\n", "1. «a\n5. b\n6. c»\n");
}

#[test]
fn code_goes_in_an_item_but_not_in_a_task() {
    let code = "«```\na\n\nb\n```»\n";
    makes(BulletList, code, "- «```\n  a\n\n  b\n  ```»\n");
    makes(
        NumberedList,
        "    «a\n\n    b»\n",
        "1.     «a\n\n       b»\n",
    );
    makes(BulletList, "- «```\n  a\n  ```»\n", "«```\na\n```»\n");
    makes(
        BulletList,
        ">«```\n>a\n>```»\n",
        ">- «```\n>   a\n>   ```»\n",
    );
    does_nothing(TaskList, code);
    makes(
        TaskList,
        "«a\n\n```\nb\n```»\n",
        "- [ ] «a\n\n```\nb\n```»\n",
    );
    does_nothing(TaskList, "- ```\n  «a»\n  ```\n");
    does_nothing(BulletList, "---\n«a: b»\n---\n");
}

#[test]
fn code_that_is_cut_into_pieces_goes_in_an_item() {
    // The line at which a piece starts is blank in one of them.
    for blank in [1, 63, 64, 65] {
        let code = |prefix: &str, first: &str, blank_line: &str| {
            let line = |line: usize| {
                if line == blank {
                    format!("{blank_line}\n")
                } else {
                    format!("{prefix}x\n")
                }
            };
            let lines: Vec<String> = (0..150).map(line).collect();
            format!("{first}```\n{}{prefix}```«»\n", lines.concat())
        };
        let plain = code("", "", "");
        makes(BulletList, &plain, &code("  ", "- ", ""));
        makes(NumberedList, &plain, &code("   ", "1. ", ""));
        makes(Quote, &plain, &code("> ", "> ", ">"));
        makes(BulletList, &code("  ", "- ", ""), &plain);
        makes(NumberedList, &code("  ", "- ", ""), &code("   ", "1. ", ""));
        makes(Quote, &code("> ", "> ", ">"), &plain);
    }
}

#[test]
fn an_empty_quote_below_a_blank_line_changes() {
    for blank in ["", "\n", "\n\n", "  \n"] {
        for after in ["", "\n", "\n\na\n"] {
            for (to, marker) in [
                (BulletList, "- "),
                (NumberedList, "1. "),
                (TaskList, "- [ ] "),
            ] {
                makes(
                    to,
                    &format!("{blank}> «»{after}"),
                    &format!("{blank}> {marker}«»{after}"),
                );
            }
            makes(
                Quote,
                &format!("{blank}> «»{after}"),
                &format!("{blank}«»{after}"),
            );
            makes(
                Code,
                &format!("{blank}> «»{after}"),
                &format!("{blank}> ```\n> «»\n> ```{after}"),
            );
        }
    }
}

#[test]
fn text_stays_out_of_an_empty_task_above() {
    for to in [TaskList, Paragraph] {
        makes(to, "- [ ] \n- [ ] «a»\n", "- [ ] \n\n«a»\n");
        makes(to, "- [ ] \n- [ ] \n- [ ] «a»\n", "- [ ] \n- [ ] \n\n«a»\n");
        makes(
            to,
            "- [ ] x\n- [ ] \n- [ ] «a»\n- [ ] b\n",
            "- [ ] x\n- [ ] \n\n«a»\n- [ ] b\n",
        );
    }
    // Without a box, there is no text that could go on.
    makes(BulletList, "- \n- «a»\n", "- \n«a»\n");
    makes(NumberedList, "1.\n2. «a»\n", "1.\n«a»\n");
    makes(
        Paragraph,
        "- a\n  - [ ] \n  - «b»\n",
        "- a\n  - [ ] \n\n  «b»\n",
    );
}

#[test]
fn an_empty_item_changes_too() {
    makes(NumberedList, "- a\n- «»\n", "- a\n1. «»\n");
    makes(TaskList, "- «»\n", "- [ ] «»\n");
    makes(TaskList, "-«»\n", "- [ ] «»\n");
    makes(TaskList, "-\t«»\n", "-\t[ ] «»\n");
    makes(NumberedList, "-«»\n  - a\n", "1.«»\n   - a\n");
    // Under text, a bullet alone would be the underline of a heading.
    makes(BulletList, "a\n# «»\n", "a\n\n- «»\n");
}

#[test]
fn text_below_its_marker_stays_there() {
    makes(NumberedList, "-\n  «a»\n", "1.\n   «a»\n");
    makes(TaskList, "-\n  «a»\n", "-\n  [ ] «a»\n");
    makes(TaskList, "-\n  # «a»\n", "-\n  [ ] «a»\n");
    makes(BulletList, "-\n  ```\n  «a»\n", "\n```\n«a»\n");
}

#[test]
fn a_tab_is_as_wide_as_before() {
    makes(
        BulletList,
        "-\t\t«code»\n\t\tmore\n",
        "      «code»\n      more\n",
    );
    makes(NumberedList, " - \t«a»\n   b\n", " 1.  «a»\n   b\n");
    makes(BulletList, ">\t-\t[x] «a»\n", ">\t-\t«a»\n");
    makes(NumberedList, ">\t- «a»\n>\t  b\n", ">\t1. «a»\n>\t   b\n");
    makes(BulletList, "a\n\n>\t# «b»\n", "a\n\n> -   «b»\n");
    makes(
        NumberedList,
        "- «a»\n  -\tb\n\n    c\n",
        "1. «a»\n   - b\n\n     c\n",
    );
}

#[test]
fn fences_can_have_an_indent() {
    makes(
        BulletList,
        "  ```\n  «a»\n   b\n  ```\n",
        "-   ```\n    «a»\n     b\n    ```\n",
    );
}

#[test]
fn other_blocks_stay() {
    makes(
        BulletList,
        "* x\n\n«a\n\n***\n\nb»\n",
        "* x\n\n* «a\n\n***\n\n* b»\n",
    );
    does_nothing(BulletList, "| «a» |\n|---|\n");
}

#[test]
fn the_state_says_whether_all_are_items() {
    let text = "- a\n- [ ] b\n1. c\n\nd\n\n    e\n";
    let states = [BulletList, NumberedList, TaskList].map(|to| {
        [2, 10, 15, 18, 25].map(|at| {
            let state = block_state(text, &split(text), ByteRange::new(at, at), to);
            (state.is_on, state.can_apply)
        })
    });
    let on = |at: usize| std::array::from_fn(|index| (index == at, true));
    let mut tasks: [(bool, bool); 5] = on(1);
    tasks[4] = (false, false);
    assert_eq!(states, [on(0), on(2), tasks]);
    let state = |range| block_state(text, &split(text), range, BulletList);
    assert!(state(ByteRange::new(0, 3)).is_on);
    assert!(!state(ByteRange::new(0, 11)).is_on);
}

/// What the text is with the marker written where the `|` is.
fn on_row(to: BlockType, before: &str) -> String {
    let caret = before.find('|').expect("a caret");
    let text = before.replacen('|', "", 1);
    let split = split(&text);
    let kept = Kept::default();
    let edited = set_block_on_row(&text, LineEnding::Lf, &split, caret as u32, to, &kept);
    let edited = edited.expect("it is written");
    let mut made = edited.made.apply(&text).expect("the range fits");
    made.insert(edited.caret as usize, '|');
    made
}

#[test]
fn an_empty_row_becomes_an_item() {
    for (to, before, after) in [
        (BulletList, "|", "- |"),
        (NumberedList, "|", "1. |"),
        (TaskList, "|", "- [ ] |"),
        (NumberedList, "1) a\n2) b\n\n|\n", "1) a\n2) b\n\n3) |\n"),
        (
            NumberedList,
            "1. a\n   1. b\n\n   |\n",
            "1. a\n   1. b\n\n   2. |\n",
        ),
        (BulletList, "* a\n\nb\n\n|\n", "* a\n\nb\n\n* |\n"),
        (BulletList, "a\n|\n", "a\n\n- |\n"),
        (TaskList, "> a\n>\n> |\n", "> a\n>\n> - [ ] |\n"),
    ] {
        assert_eq!(on_row(to, before), after);
    }
    assert_eq!(on_row(Quote, "a\n\n|\n"), "a\n\n> |\n");
    assert_eq!(on_row(BlockType::Code, "a\n\n|\n"), "a\n\n```\n|\n```\n");
    assert_eq!(
        on_row(BlockType::Code, "> a\n>\n> |\n"),
        "> a\n>\n> ```\n> |\n> ```\n"
    );
}

#[test]
fn mixed_line_endings_stay() {
    let text = "a\r\nb\rc\n\nd\r\n";
    let all = ByteRange::new(0, text.len() as u32);
    let shifted = set_block(text, LineEnding::Crlf, &split(text), all, BulletList);
    let after = shifted.and_then(|shifted| shifted.edited.made.apply(text));
    assert_eq!(after.as_deref(), Some("- a\r\n  b\r  c\n\n- d\r\n"));
}
