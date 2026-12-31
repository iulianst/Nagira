//! A block that is drawn is deleted as a block without text of its own. A closed `math` block stays one while it is
//! edited.

use nagira_core::newline::dominant;
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{
    Edited, Kept, Spot, delete, delete_between, enter, insert, source_between, unindent,
};
use nagira_markdown::{Piece, PieceKind, split};

const MATH: &str = "```math\nx\n```";
const DIAGRAM: &str = "```mermaid\nx\n```";
const TABLE: &str = "| a |\n|---|";

/// The edit that `act` makes in the only code of `text`.
fn edited(text: &str, act: impl Fn(Spot<'_>) -> Option<Edited>) -> Edited {
    let split = split(text);
    let is_code = |piece: &Piece| matches!(piece.kind, PieceKind::Code(_));
    let piece = split.pieces.iter().position(is_code).expect("code");
    let at = Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece,
    };
    act(at).expect("an edit")
}

/// The text after `edited`, with `¦` at the caret.
fn after(text: &str, edited: &Edited) -> String {
    let (made, caret) = edited.made.clone().apart_at(text, edited.caret);
    let mut after = made.apply(text).expect("a place in the text");
    after.insert(caret as usize, '¦');
    after
}

fn typed(text: &str, at: u32, new: &str) -> Edited {
    edited(text, |spot| {
        insert(spot, ByteRange::new(at, at), new, &Kept::default())
    })
}

#[test]
fn a_closing_line_makes_the_fences_longer() {
    let text = "```math\nx\n```\n";
    let made = typed(text, 9, "\n```");
    assert_eq!(after(text, &made), "````math\nx\n```¦\n````\n");
    assert_eq!(made.caret, 14);
    assert_eq!(
        made.made,
        Replacement {
            range: ByteRange::new(3, 10),
            text: "`math\nx\n```\n`".to_owned(),
        }
    );
    for (text, at, new, wanted) in [
        ("~~~math\nx\n~~~\n", 9, "\n~~~", "~~~~math\nx\n~~~¦\n~~~~\n"),
        // The other marks close nothing.
        ("~~~math\nx\n~~~\n", 9, "\n```", "~~~math\nx\n```¦\n~~~\n"),
        ("```math\nx\n```\n", 9, "\n``", "```math\nx\n``¦\n```\n"),
        ("```math\nx\n```\n", 9, "\n```y", "```math\nx\n```y¦\n```\n"),
        (
            "```math\nx\n```\n",
            9,
            "\n    ```",
            "```math\nx\n    ```¦\n```\n",
        ),
        // The longest line counts, and one with blanks around it too.
        (
            "```math\nx\n```\n",
            9,
            "\n`````\n  ``` ",
            "``````math\nx\n`````\n  ``` ¦\n``````\n",
        ),
        // A closing fence that is long enough stays.
        (
            "```math\nx\n`````\n",
            9,
            "\n```",
            "````math\nx\n```¦\n`````\n",
        ),
        (
            "```math\nx\n`````\n",
            9,
            "\n`````",
            "``````math\nx\n`````¦\n``````\n",
        ),
        // The last mark of a line that was there.
        ("```math\n``\n```\n", 10, "`", "````math\n```¦\n````\n"),
        // Code without a line.
        ("```math\n```\n", 8, "```", "````math\n```¦\n````\n"),
        (
            "> ```math\n> x\n> ```\n",
            13,
            "\n```",
            "> ````math\n> x\n> ```¦\n> ````\n",
        ),
        (
            "- ```math\n  x\n  ```",
            13,
            "\n```",
            "- ````math\n  x\n  ```¦\n  ````",
        ),
        (
            ">  ```math\n>  x\n> ```\n",
            15,
            "\n```",
            ">  ````math\n>  x\n>  ```¦\n> ````\n",
        ),
        (
            "```math\r\nx\r\n```\r\n",
            10,
            "\n```",
            "````math\r\nx\r\n```¦\r\n````\r\n",
        ),
        // Code that is no formula ends there, with the end that it has.
        ("```rs\nx\n```\n", 7, "\n```", "```rs\nx\n```¦\n"),
        ("```math\nx", 9, "\n```", "```math\nx\n```¦"),
    ] {
        assert_eq!(
            after(text, &typed(text, at, new)),
            wanted,
            "{new:?} in {text:?}"
        );
    }
}

#[test]
fn each_edit_of_a_line_can_make_the_fences_longer() {
    let text = "```math\nx```\n```\n";
    let made = edited(text, |at| {
        Some(delete(at, ByteRange::new(8, 9), &Kept::default()))
    });
    assert_eq!(after(text, &made), "````math\n¦```\n````\n");
    let made = edited(text, |at| enter(at, 9));
    assert_eq!(after(text, &made), "````math\nx\n¦```\n````\n");
    let text = "```math\n    ```\n```\n";
    let made = edited(text, |at| unindent(at, 15));
    assert_eq!(after(text, &made), "````math\n```¦\n````\n");
}

/// `template` with `block` in the place of `{}`: each line of it after what is on that line of the template before it,
/// where a list marker is the indent of its item.
fn with_block(template: &str, block: &str) -> (String, ByteRange) {
    let place = template.find("{}").expect("a place");
    let line = template[..place].rfind('\n').map_or(0, |at| at + 1);
    let before = &template[line..place];
    let prefix = before.replace(['-', '1', '.'], " ");
    let text = template.replace("{}", &block.replace('\n', &format!("\n{prefix}")));
    let end = line + before.len() + block.replace('\n', &format!("\n{prefix}")).len();
    (text, ByteRange::new(line as u32, end as u32))
}

fn deleted(text: &str, range: ByteRange) -> String {
    let edited = delete_between(text, dominant(text), &split(text), range).expect("an edit");
    after(text, &edited)
}

#[test]
fn a_drawn_block_goes_whole() {
    for (template, wanted) in [
        ("a\n\n{}\n\nb\n", "a\n\n¦\n\nb\n"),
        ("{}\n", "¦\n"),
        ("{}", "¦"),
        ("a\n\n{}", "a\n\n¦"),
        ("a\n\n{}\n", "a\n\n¦\n"),
        ("> {}\n", "> ¦\n"),
        ("> a\n>\n> {}\n>\n> b\n", "> a\n>\n> ¦\n>\n> b\n"),
        ("- {}\n", "- ¦\n"),
        ("- {}\n- b\n", "- ¦\n- b\n"),
        ("- a\n\n  {}\n\n  b\n", "- a\n\n  ¦\n\n  b\n"),
        ("1. a\n\n   {}\n2. b\n", "1. a\n\n   ¦\n2. b\n"),
        ("> - a\n>\n>   {}\n", "> - a\n>\n>   ¦\n"),
        ("- a\n\n{}\n\n- b\n", "- a\n\n¦\n\n- b\n"),
        ("# a\n{}\n# b\n", "# a\n¦\n# b\n"),
    ] {
        for ending in ["\n", "\r\n", "\r"] {
            let template = template.replace('\n', ending);
            let [math, diagram, table] = [MATH, DIAGRAM, TABLE].map(|block| {
                let (text, range) = with_block(&template.replace(ending, "\n"), block);
                let start = text[..range.start as usize].replace('\n', ending).len();
                let end = text[..range.end as usize].replace('\n', ending).len();
                let range = ByteRange::new(start as u32, end as u32);
                deleted(&text.replace('\n', ending), range)
            });
            assert_eq!(math, wanted.replace('\n', ending), "{template:?}");
            assert_eq!(math, table, "{template:?}");
            assert_eq!(math, diagram, "{template:?}");
        }
    }
}

#[test]
fn a_selection_takes_a_drawn_block_whole_or_not_at_all() {
    for drawn in [MATH, DIAGRAM] {
        is_taken_whole(drawn);
    }
    // One that has no end, or is too long for a formula, is code.
    let long = format!("ab\n\n```math\n{}```\n", "xy\n".repeat(6000));
    let to = long.len() as u32 - 6;
    assert!(deleted(&long, ByteRange::new(1, to)).ends_with("¦\n\n```math\ny\n```\n"));
    // A diagram of any length is drawn.
    let long = long.replace("math", "mermaid");
    let to = long.len() as u32 - 6;
    assert_eq!(
        deleted(&long, ByteRange::new(1, to)),
        long.replacen('b', "¦", 1)
    );
}

fn is_taken_whole(drawn: &str) {
    let text = format!("ab\n\n{drawn}\n\ncd\n");
    let at = |part: &str| text.find(part).expect("a place") as u32;
    let block = at("```m");
    let end = block + drawn.len() as u32;
    assert_eq!(deleted(&text, ByteRange::new(1, at("\ncd") + 2)), "a¦d\n");
    assert_eq!(deleted(&text, ByteRange::new(1, end)), "a¦\n\ncd\n");
    assert_eq!(
        deleted(&text, ByteRange::new(block, at("\ncd") + 2)),
        "ab\n\n¦d\n"
    );
    let copied = |start, end| {
        let range = ByteRange::new(start, end);
        source_between(&text, dominant(&text), &split(&text), range)
    };
    assert_eq!(copied(block, end), drawn);
    assert_eq!(copied(1, end), format!("b\n\n{drawn}"));
    // An end within the block leaves it, for a copy too.
    let inside = at("\nx") + 1;
    assert_eq!(
        deleted(&text, ByteRange::new(1, inside)),
        format!("a¦\n\n{drawn}\n\ncd\n")
    );
    assert_eq!(copied(1, inside), "b");
}

#[test]
fn text_right_below_a_drawn_block_that_goes_stays_a_block() {
    for (template, wanted) in [
        ("{}\na\n---\n", "¦\n\na\n---\n"),
        ("> {}\na\nb\n---\n", "> ¦\n\na\nb\n---\n"),
        ("- {}\na\n", "- ¦\n\na\n"),
        ("> - {}\n>   a\n", "> - ¦\n>   a\n"),
        ("{}\n- a\n", "¦\n- a\n"),
    ] {
        let [math, diagram, rule] = [MATH, DIAGRAM, "***"].map(|block| {
            let (text, range) = with_block(template, block);
            deleted(&text, range)
        });
        assert_eq!(math, wanted, "{template:?}");
        assert_eq!(math, rule, "{template:?}");
        assert_eq!(math, diagram, "{template:?}");
    }
    // One that stays needs no blank line below it.
    let text = format!("{MATH}\nab\n\ncd\n");
    let range = ByteRange::new(14, text.len() as u32 - 2);
    assert_eq!(deleted(&text, range), format!("{MATH}\n¦d\n"));
}
