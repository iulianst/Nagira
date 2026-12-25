use nagira_core::newline::LineEnding;
use nagira_markdown::edit::{BlockType, Format, TableEdit};
use rune::{Key, Runtime};

use crate::State;
use crate::commands::Command;
use crate::page::cells::tests::{goes_back, open, shown};
use crate::page::commands::tests::{can_apply, is_on, run};
use crate::page::keys::tests::press;
use crate::page::tests::{assert_focused, page, text};
use crate::page::{Selected, Where};

const EMPTY: &str = "| ¦ |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |";

/// Runs a command, and checks the document, the caret and the focus, and that Undo takes it back.
fn makes(before: &str, command: Command, after: &str) {
    let mut rt = open(before);
    run(&mut rt, command);
    assert_eq!(shown(&rt), after, "{command:?} in {before:?}");
    assert_focused(&rt, after);
    goes_back(&mut rt, before);
}

/// The table that a command puts in, in lines that end with `ending` and `prefix`.
fn empty(ending: LineEnding, prefix: &str) -> String {
    EMPTY.replace('\n', &format!("{}{prefix}", ending.as_str()))
}

#[test]
fn a_table_goes_below_the_block_with_the_caret() {
    let (lf, crlf) = (LineEnding::Lf, LineEnding::Crlf);
    for (before, start, ending, prefix, end) in [
        ("o¦ne\n\ntwo\n", "one\n\n", lf, "", "\n\ntwo\n"),
        (
            "o¦ne\r\n\r\ntwo\r\n",
            "one\r\n\r\n",
            crlf,
            "",
            "\r\n\r\ntwo\r\n",
        ),
        ("# o¦ne", "# one\n\n", lf, "", ""),
        ("> o¦ne\n\ntwo", "> one\n>\n> ", lf, "> ", "\n\ntwo"),
        (
            "```\na¦\n\nb\n```\n\ntwo",
            "```\na\n\nb\n```\n\n",
            lf,
            "",
            "\n\ntwo",
        ),
        ("¦", "", lf, "", ""),
    ] {
        let after = format!("{start}{}{end}", empty(ending, prefix));
        makes(before, Command::InsertTable, &after);
    }
}

#[test]
fn a_table_goes_in_the_empty_row_with_the_caret() {
    let mut rt = open("one¦\n\ntwo\n");
    press(&mut rt, Key::Enter);
    run(&mut rt, Command::InsertTable);
    assert_eq!(shown(&rt), format!("one\n\n{EMPTY}\n\ntwo\n"));
    assert_focused(&rt, "in the new table");
}

#[test]
fn rows_and_columns_come_and_go() {
    let source = "| a | b |\n|---|---|\n| c¦ | d |\n\nx\n";
    for (edit, after) in [
        (
            TableEdit::RowAbove,
            "| a | b |\n|---|---|\n| ¦ |  |\n| c | d |\n\nx\n",
        ),
        (
            TableEdit::RowBelow,
            "| a | b |\n|---|---|\n| c | d |\n| ¦ |  |\n\nx\n",
        ),
        (TableEdit::DeleteRow, "| a¦ | b |\n|---|---|\n\nx\n"),
        (TableEdit::DeleteColumn, "| b |\n|---|\n| ¦d |\n\nx\n"),
    ] {
        let mut rt = open(source);
        run(&mut rt, Command::Table(edit));
        assert_eq!(
            shown(&rt).replace('¦', ""),
            after.replace('¦', ""),
            "{edit:?}"
        );
        assert!(matches!(page(&rt).active.place, Where::Cell(_)), "{edit:?}");
        assert_focused(&rt, after);
        goes_back(&mut rt, source);
    }
    for edit in [TableEdit::ColumnLeft, TableEdit::ColumnRight] {
        let mut rt = open(source);
        run(&mut rt, Command::Table(edit));
        press(&mut rt, Key::Text("n".into()));
        let row = text(&rt).lines().nth(2).expect("the row").to_owned();
        let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        let expected = if edit == TableEdit::ColumnLeft {
            ["n", "c", "d"]
        } else {
            ["c", "n", "d"]
        };
        assert_eq!(cells, expected);
    }
}

#[test]
fn the_table_is_deleted() {
    let mut rt = open("one\n\n| a |\n|---|\n| b¦ |\n\ntwo\n");
    run(&mut rt, Command::DeleteTable);
    assert!(!text(&rt).contains('|'), "{}", text(&rt));
    assert!(text(&rt).starts_with("one\n\n") && text(&rt).ends_with("\n\ntwo\n"));
    assert_focused(&rt, "after the table");
    goes_back(&mut rt, "one\n\n| a |\n|---|\n| b¦ |\n\ntwo\n");
}

#[test]
fn what_cannot_be_is_greyed() {
    let table = |edit| Command::Table(edit);
    let rt = open("| a¦ |\n|---|\n| b |\n");
    for command in [
        table(TableEdit::RowAbove),
        table(TableEdit::DeleteRow),
        table(TableEdit::DeleteColumn),
        Command::InsertTable,
        Command::Block(BlockType::Heading(1)),
        Command::Block(BlockType::Quote),
    ] {
        assert!(!can_apply(&rt, command), "{command:?} in the header");
    }
    for command in [
        table(TableEdit::RowBelow),
        Command::DeleteTable,
        Command::Link,
    ] {
        assert!(can_apply(&rt, command), "{command:?}");
    }
    let rt = open("one¦\n\n| a |\n|---|\n");
    assert!(can_apply(&rt, Command::InsertTable));
    for command in [table(TableEdit::RowBelow), Command::DeleteTable] {
        assert!(!can_apply(&rt, command), "{command:?} outside of a table");
    }
}

fn select(rt: &mut Runtime<State>, anchor: u32, caret: u32) {
    rt.update(move |s: &mut State, _| {
        s.on_page(|page, doc| page.select(doc.text(), Selected { anchor, caret }));
    });
}

#[test]
fn a_cell_takes_formats_and_a_link() {
    let mut rt = open("| one¦ two | b |\n|---|---|\n");
    run(&mut rt, Command::Text(Format::Strong));
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), "| one**x¦** two | b |\n|---|---|\n");
    let mut rt = open("| on¦e two | b |\n|---|---|\n");
    run(&mut rt, Command::Text(Format::Emphasis));
    assert_eq!(shown(&rt), "| *on¦e* two | b |\n|---|---|\n");
    assert!(is_on(&rt, Command::Text(Format::Emphasis)));
    let mut rt = open("| one two¦ | b |\n|---|---|\n");
    select(&mut rt, 6, 9);
    run(&mut rt, Command::Text(Format::Strong));
    assert_eq!(shown(&rt), "| one **«two¦** | b |\n|---|---|\n");
    rt.update(|s: &mut State, _| {
        s.on_page(|page, doc| assert!(page.set_link(doc, "two", "u")));
    });
    assert!(text(&rt).contains("](u)"), "{}", text(&rt));
    assert!(matches!(page(&rt).active.place, Where::Cell(_)));
}
