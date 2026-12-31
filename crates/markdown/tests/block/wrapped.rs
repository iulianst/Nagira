//! Quotes and code blocks around blocks.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::BlockType::{
    BulletList, Code, Heading, NumberedList, Paragraph, Quote, TaskList,
};
use nagira_markdown::edit::{block_state, block_type, set_block};
use nagira_markdown::split;

use crate::command::{does_nothing, makes, marked, selected};

#[test]
fn a_quote_goes_around_all_of_the_blocks() {
    makes(Quote, "«a»\n", "> «a»\n");
    makes(Quote, "«a\n\nb»\n\nc\n", "> «a\n>\n> b»\n\nc\n");
    makes(
        Quote,
        "«a\n\n| b |\n|---|\n\n***\n\n```\nc\n\nd\n```»\n",
        "> «a\n>\n> | b |\n> |---|\n>\n> ***\n>\n> ```\n> c\n>\n> d\n> ```»\n",
    );
    makes(Quote, "# «a»\n", "> # «a»\n");
    makes(Quote, "\n«a»\n\n", "\n> «a»\n\n");
    makes(Quote, "- a\n-«»\n", "- a\n- > «»\n");
    makes(Quote, "«| a |\n|---|»\n", "> «| a |\n> |---|»\n");
}

#[test]
fn a_part_of_a_formula_is_in_its_block() {
    makes(
        Quote,
        "```math\n«x»+y\n```\n",
        "> ```math\n> «x»+y\n> ```\n",
    );
}

#[test]
fn what_is_drawn_is_no_code_that_becomes_text() {
    for drawn in ["```math\nx\n```", "```mermaid\nx\n```"] {
        stays_drawn(drawn);
    }
}

fn stays_drawn(formula: &str) {
    does_nothing(Paragraph, &format!("«{formula}»\n"));
    makes(
        Paragraph,
        &format!("# «a\n\n{formula}\n\n```\nb»\n```\n"),
        &format!("«a\n\n{formula}\n\nb»\n"),
    );
    // As a table, it goes into code as it is written, and comes out of it again.
    let code = format!("````\n«a\n\n{formula}»\n````\n");
    makes(Code, &format!("«a\n\n{formula}»\n"), &code);
    makes(Code, &code, &format!("«a\n\n{formula}»\n"));
    let split = split(formula);
    assert_eq!(block_type(formula, &split, formula.len() as u32 - 4), None);
}

#[test]
fn commands_and_a_diagram() {
    let diagram = "```mermaid\nA\n```";
    let quoted = "> ```mermaid\n> A\n> ```";
    for (to, new) in [
        (Quote, "> «```mermaid\n> A\n> ```»"),
        (BulletList, "- «```mermaid\n  A\n  ```»"),
        (NumberedList, "1. «```mermaid\n   A\n   ```»"),
    ] {
        makes(to, &format!("«{diagram}»\n"), &format!("{new}\n"));
        makes(
            to,
            &format!("a\n\n«{diagram}»\n\nb\n"),
            &format!("a\n\n{new}\n\nb\n"),
        );
        makes(to, &format!("{new}\n"), &format!("«{diagram}»\n"));
    }
    for to in [Paragraph, Heading(2), TaskList, Code] {
        does_nothing(to, &format!("«{diagram}»\n"));
        does_nothing(to, &format!("a\n\n«{diagram}»\n\nb\n"));
    }
    // Beside code, which is text, and beside another diagram.
    let code = "```\nb\n```";
    makes(
        Quote,
        &format!("«{diagram}\n\n{diagram}»\n"),
        &format!("«{quoted}\n>\n{quoted}»\n").replacen("«> ", "> «", 1),
    );
    makes(
        Paragraph,
        &format!("«{diagram}\n\n{code}»\n"),
        &format!("«{diagram}\n\nb»\n"),
    );
    makes(
        Code,
        &format!("«{diagram}\n\n{code}»\n"),
        &format!("````\n«{diagram}\n\n{code}»\n````\n"),
    );
    makes(
        Code,
        &format!("«{diagram}\n\n{diagram}»\n"),
        &format!("````\n«{diagram}\n\n{diagram}»\n````\n"),
    );
    makes(
        TaskList,
        &format!("«a\n\n{diagram}»\n"),
        &format!("- [ ] «a\n\n{diagram}»\n"),
    );
}

#[test]
fn a_quote_takes_in_whole_items() {
    makes(Quote, "- «a\n- b»\n", "> - «a\n> - b»\n");
    makes(Quote, "- «a\n- b»\n- c\n", "> - «a\n> - b»\n- c\n");
    makes(
        Quote,
        "- x\n  - «a\n- b»\n  - c\n",
        "> - x\n>   - «a\n> - b»\n>   - c\n",
    );
    // An item that holds all of it stays around it.
    makes(Quote, "- «a»\n- b\n", "- > «a»\n- b\n");
    makes(Quote, "- «a\n\n  b»\n", "- > «a\n  >\n  > b»\n");
    makes(Quote, "- «a\n  - b»\n", "- > «a\n  > - b»\n");
    makes(Quote, "- a\n\n  «b»\n", "- a\n\n  > «b»\n");
}

#[test]
fn a_task_goes_in_with_its_box() {
    makes(Quote, "- [x] «a»\n- b\n", "> - [x] «a»\n- b\n");
    makes(Quote, "- [ ] a\n\n  «b»\n", "- [ ] a\n\n  > «b»\n");
    makes(Quote, "- [ ] «a\n\n  b»\n", "> - [ ] «a\n>\n>   b»\n");
    makes(Code, "- [ ] «a\n\n  b»\n", "```\n- [ ] «a\n\n  b»\n```\n");
}

#[test]
fn text_below_its_marker_stays_there() {
    makes(Quote, "-\n  «a»\n", "-\n  > «a»\n");
    makes(Quote, "-\n  «a\n\n  b»\n", "-\n  > «a\n  >\n  > b»\n");
    makes(Code, "-\n  «a\n\n  b»\n", "-\n  ```\n  «a\n\n  b»\n  ```\n");
    makes(Code, "-\n  ## «a»\n  b\n", "-\n  ```\n  «a»\n  ```\n  b\n");
    makes(Code, "-\n  ```\n  «a»\n  ```\n", "-\n  «a»\n");
    makes(Code, "-\n  - «a»\n", "-\n  ```\n  «a»\n  ```\n");
}

#[test]
fn an_item_in_the_marker_line_of_another() {
    makes(Code, "- - «a»\n", "- ```\n  «a»\n  ```\n");
    makes(
        Code,
        "-   - «a\n      b»\n",
        "-   ```\n    «a\n    b»\n    ```\n",
    );
}

#[test]
fn a_blank_line_keeps_a_list_out_of_the_quote_above() {
    makes(
        Quote,
        "2. a\n3. «b\n4. c»\n5. d\n",
        "2. a\n\n> 3. «b\n> 4. c»\n\n5. d\n"
            .replacen("\n\n>", "\n>", 1)
            .as_str(),
    );
}

#[test]
fn a_quote_around_all_of_it_goes() {
    makes(Quote, "> «a»\n", "«a»\n");
    makes(Quote, "> «a»\n>\n> b\n>\n\nc\n", "«a»\n\nb\n\n\nc\n");
    makes(Quote, "> a\n«b»\n", "a\n«b»\n");
    makes(Quote, "> > «a»\n", "> «a»\n");
    makes(Quote, "> - «a»\n>   b\n", "- «a»\n  b\n");
    makes(Quote, "- > «a»\n", "- «a»\n");
    makes(Quote, "b\n> «a»\n", "b\n\n«a»\n");
    makes(
        Quote,
        "> ```\n> «a\n>\n> b»\n> ```\n",
        "```\n«a\n\nb»\n```\n",
    );
    makes(Quote, ">\n> «a»\n", "\n«a»\n");
    makes(Quote, "a\n\n>\n> ***«»\n", "a\n\n\n***«»\n");
    // Two quotes are not one.
    makes(Quote, "> «a\n\n> b»\n", "> > «a\n>\n> > b»\n");
    makes(Quote, "> «a»\n\n> b\n", "«a»\n\n> b\n");
}

#[test]
fn a_quote_that_would_let_code_go_on_stays() {
    does_nothing(Quote, "> ```\n> «a»\n\nb\n");
}

#[test]
fn fences_go_around_the_source() {
    makes(Code, "«*a*»\n", "```\n«*a*»\n```\n");
    makes(Code, "«a\n\n- b»\n\nc\n", "```\n«a\n\n- b»\n```\n\nc\n");
    makes(
        Code,
        "x\n\n> «a\n>\n> b»\n",
        "x\n\n> ```\n> «a\n>\n> b»\n> ```\n",
    );
    makes(Code, "- «a\n- b»\n", "```\n- «a\n- b»\n```\n");
    makes(Code, "- «a\n\n  b»\n", "- ```\n  «a\n\n  b»\n  ```\n");
    makes(
        Code,
        "«a\n\n> b»\n>\n\nc\n",
        "```\n«a\n\n> b»\n>\n```\n\nc\n",
    );
    makes(
        Code,
        "> «a\n>\n> b»\n>\n\nc\n",
        "> ```\n> «a\n>\n> b»\n> ```\n>\n\nc\n",
    );
    makes(Code, "«a»", "```\n«a»\n```");
    // A line of a quote can be without its marker, but not one of code in it.
    makes(Code, "> «a\nb»\n", "> ```\n> «a\n> b»\n> ```\n");
}

#[test]
fn a_heading_or_item_alone_loses_its_marker_in_code() {
    makes(
        Code,
        "## «a» ##\n",
        "```\n«a» \n```\n".replace("» ", "»").as_str(),
    );
    makes(Code, "«a»\n===\nb\n", "```\n«a»\n```\nb\n");
    makes(Code, "- «a»\n", "```\n«a»\n```\n");
    makes(Code, "- [ ] «a»\n  - b\n", "```\n«a»\n```\n- b\n");
    makes(Code, "1. a\n2. «b»\n", "1. a\n```\n«b»\n```\n");
    makes(Code, "- # «a»\n", "- ```\n  «a»\n  ```\n");
}

#[test]
fn fences_are_longer_than_those_in_the_text() {
    makes(
        Code,
        "«a\n\n```\nb\n```»\n",
        "````\n«a\n\n```\nb\n```»\n````\n",
    );
    makes(Code, "«a ````` b»\n", "``````\n«a ````` b»\n``````\n");
    // They are written as the nearest ones are.
    makes(
        Code,
        "~~~\nx\n~~~\n\n«a»\n",
        "~~~\nx\n~~~\n\n~~~\n«a»\n~~~\n",
    );
}

#[test]
fn code_becomes_text() {
    for to in [Code, Paragraph] {
        makes(to, "```rs\n«a»\n\n*b*\n```\n", "«a»\n\n*b*\n");
        makes(to, "    «a»\n\n    b\n", "«a»\n\nb\n");
        makes(to, "\t«a»\n\t\tb\n", "«a»\n\tb\n");
        makes(to, "- ```\n  «a»\n  ```\n- b\n", "- «a»\n- b\n");
        makes(to, "> ```\n> «a»\n> ```\n", "> «a»\n");
        makes(to, "x\n```\n«a»\n```\ny\n", "x\n\n«a»\n\ny\n");
        makes(to, "```\n«- a»\n```\n", "«- a»\n");
        makes(to, "```\n«a»\n", "«a»\n");
    }
    makes(Code, "```\n«a\n```\n\n    b»\n", "«a\n\nb»\n");
    makes(Paragraph, "# «a\n\n```\nb\n```»\n", "«a\n\nb»\n");
}

#[test]
fn code_that_would_do_harm_as_text_stays() {
    does_nothing(Code, "```\n«[a]: /u»\n```\n\n[a]\n");
    does_nothing(Code, "````\n«```»\n````\n\nb\n");
    does_nothing(Code, "```\n«- a»\n```\n\n  b\n");
    does_nothing(Code, "---\n«a: b»\n---\n");
}

#[test]
fn a_definition_in_code_would_be_gone() {
    does_nothing(Code, "«a\n\n[b]: /u\n\nc»\n\n[b]\n");
    makes(BulletList, "«[b]»\n\n[b]: /u\n", "- «[b]»\n\n[b]: /u\n");
}

#[test]
fn the_state_says_what_is_around_all() {
    let text = "> a\n>\n> b\n\n```\nc\n```\n";
    let state = |start, end, to| {
        let state = block_state(text, &split(text), ByteRange::new(start, end), to);
        (state.is_on, state.can_apply)
    };
    assert_eq!(state(2, 2, Quote), (true, true));
    assert_eq!(state(2, 8, Quote), (true, true));
    assert_eq!(state(2, 17, Quote), (false, true));
    assert_eq!(state(16, 16, Code), (true, true));
    assert_eq!(state(2, 17, Code), (false, true));
    assert_eq!(state(16, 16, Paragraph), (false, true));
    assert_eq!(block_type(text, &split(text), 16), Some(Code));
}

#[test]
fn a_selection_stays_in_a_text_with_mixed_line_endings() {
    for (before, after) in [
        ("> a\r> \n> «b»\n", "a\r\r\n«b»\n"),
        ("> «a\r> \n> b\r> \n> c»\n", "«a\r\r\nb\r\r\nc»\n"),
        ("> a\r> «\n> b»\n", "a\r«\r\nb»\n"),
        ("> «a\r> \n>» \n", "«a\r\r\n»\n"),
        ("> a\r> \n> «b\r> \n»", "a\r\r\n«b\r\n\n»"),
        ("> a\r> \n«> b»\n", "a\r\r\n«b»\n"),
    ] {
        let (text, range) = selected(before);
        let made = set_block(&text, LineEnding::Lf, &split(&text), range, Quote).map(|shifted| {
            let made = shifted.edited.made.apply(&text).expect("the range fits");
            marked(&made, shifted.range)
        });
        assert_eq!(made.as_deref(), Some(after), "{before:?}");
    }
}
