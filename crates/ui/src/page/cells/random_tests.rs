//! Random keys, clicks and commands in tables.

use nagira_markdown::Grid;
use nagira_markdown::edit::{Format, TableEdit};
use proptest::prelude::*;
use rune::{Key, KeyEvent, Mods, Runtime};

use crate::State;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::page::commands::tests::run;
use crate::page::tests::{assert_focused, click_at, open_at, page, text};
use crate::page::whole_tests::{check, steps};
use crate::page::{CellPlace, Where};
use crate::tests::helpers::{primary, settle};

const TABLES: [&str; 7] = [
    "| a | b |\n|---|---|\n| c | d |",
    "|a|**b c**|\n|:-:|--:|\n|c|\n||`d`|",
    "a | b\n-|-\nc \\| d | [e](u)\nf",
    "|  |  |\n|---|---|\n|  |  |",
    "| ![a](u) | b |\n|---|---|\n| c | ![d](u) |",
    "| a |\n|---|",
    "| *a* b |\n|---|\n| ~~c~~ |\n| <b> |",
];

#[derive(Clone, Debug)]
enum Act {
    Press(Key, bool),
    Click(f32, f32),
    Run(Command),
}

fn act() -> impl Strategy<Value = Act> {
    let typed = ["x", "é", " ", "*", "`", "|", "\\", "-", "<", "["];
    let typed = prop::sample::select(typed.to_vec()).prop_map(|text| Key::Text(text.to_owned()));
    let keys = [
        Key::Enter,
        Key::Backspace,
        Key::Delete,
        Key::Tab,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
    ];
    let commands = [
        Command::InsertTable,
        Command::DeleteTable,
        Command::Table(TableEdit::RowAbove),
        Command::Table(TableEdit::RowBelow),
        Command::Table(TableEdit::ColumnLeft),
        Command::Table(TableEdit::ColumnRight),
        Command::Table(TableEdit::DeleteRow),
        Command::Table(TableEdit::DeleteColumn),
        Command::Text(Format::Strong),
        Command::Text(Format::Code),
    ];
    prop_oneof![
        4 => typed.prop_map(|key| Act::Press(key, false)),
        5 => (prop::sample::select(keys.to_vec()), prop::bool::weighted(0.25))
            .prop_map(|(key, shift)| Act::Press(key, shift)),
        2 => (290.0_f32..500.0, 60.0_f32..350.0).prop_map(|(x, y)| Act::Click(x, y)),
        2 => prop::sample::select(commands.to_vec()).prop_map(Act::Run),
    ]
}

/// A table by itself, or between text, in a quote or in an item.
fn source() -> impl Strategy<Value = String> {
    let around = prop::sample::select(vec![
        ("", "", ""),
        ("one\n\n", "", "\n\ntwo\n"),
        ("> ", "> ", "\n\ntwo"),
        ("- ", "  ", "\n- two\n"),
    ]);
    let table = prop::sample::select(TABLES.to_vec());
    let ending = prop::sample::select(vec!["\n", "\r\n"]);
    (around, table, ending).prop_map(|((before, prefix, after), table, ending)| {
        let table = table.replace('\n', &format!("\n{prefix}"));
        format!("{before}{table}{after}").replace('\n', ending)
    })
}

/// The Markdown of each cell of the table at `piece`, and what is around the table.
fn cells(rt: &Runtime<State>, piece: usize) -> Option<(Vec<Vec<String>>, [String; 2])> {
    let (page, text) = (page(rt), text(rt));
    let grid: Grid = page.grid(text, piece)?;
    let table = page.bounds(text, piece)?;
    let cell = |row, column| {
        let cell = grid.cell(row, column)?;
        Some(text[cell.content.start as usize..cell.content.end as usize].to_owned())
    };
    let rows = (0..grid.rows()).map(|row| {
        let cells = (0..grid.columns()).filter_map(|column| cell(row, column));
        cells.collect()
    });
    let around = [
        text[..table.start as usize].to_owned(),
        text[table.end as usize..].to_owned(),
    ];
    Some((rows.collect(), around))
}

/// Checks that a letter came into the cell at `own`, and that nothing else changed.
fn check_typed(
    rt: &Runtime<State>,
    own: CellPlace,
    was: &(Vec<Vec<String>>, [String; 2]),
) -> Result<(), TestCaseError> {
    let is = cells(rt, own.piece);
    let Some((rows, around)) = is else {
        return Err(TestCaseError::fail("the table is gone"));
    };
    prop_assert_eq!(&around, &was.1);
    prop_assert_eq!(rows.len(), was.0.len());
    for (row, (is, was)) in rows.iter().zip(&was.0).enumerate() {
        prop_assert_eq!(is.len(), was.len());
        for (column, (is, was)) in is.iter().zip(was).enumerate() {
            if (row, column) == (own.row, own.column) {
                let count = |text: &str| text.matches('x').count();
                prop_assert_eq!(count(is), count(was) + 1);
            } else {
                prop_assert_eq!(is, was);
            }
        }
    }
    Ok(())
}

fn make(rt: &mut Runtime<State>, act: &Act) {
    match act {
        Act::Click(x, y) => {
            rt.frame(1.0);
            click_at(rt, *x, *y);
        }
        Act::Run(command) => run(rt, *command),
        Act::Press(key, shift) => {
            let mods = Mods {
                shift: *shift,
                ..Mods::default()
            };
            let key = key.clone();
            rt.key(KeyEvent { key, mods });
            settle(rt);
        }
    }
}

fn place(rt: &Runtime<State>) -> (String, u32, Where) {
    let page = page(rt);
    (text(rt).to_owned(), page.caret(), page.active.place)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn random_acts_in_a_table_change_only_what_they_name(
        source in source(),
        acts in prop::collection::vec(act(), 25),
    ) {
        let mut rt = open_at(&source, source.find('|').unwrap_or(0) as u32);
        for act in acts {
            rt.state.doc.as_mut().expect("the document").end_run();
            let was = place(&rt);
            let count = steps(&rt, Way::Undo);
            let own = page(&rt).active_cell();
            let own = own.filter(|_| page(&rt).ends().range().is_empty());
            let before = own.and_then(|own| Some((own, cells(&rt, own.piece)?)));
            make(&mut rt, &act);
            let what = || format!("{act:?} at {was:?} gave {:?}", place(&rt));
            check(&rt).map_err(|problem| TestCaseError::fail(format!("{}: {problem}", what())))?;
            assert_focused(&rt, &what());
            let is_letter = matches!(&act, Act::Press(Key::Text(typed), _) if typed == "x");
            if let Some((own, before)) = before.filter(|_| is_letter) {
                check_typed(&rt, own, &before)
                    .map_err(|problem| TestCaseError::fail(format!("{}: {problem}", what())))?;
            }
            if steps(&rt, Way::Undo) == count {
                prop_assert_eq!(text(&rt), &was.0, "{:?} is not recorded", act);
                continue;
            }
            let is = place(&rt);
            rt.key(primary('z'));
            settle(&mut rt);
            // Enter over a selection opens a row that is not written. The first undo only closes that.
            if matches!(is.2, Where::New(_)) {
                prop_assert_eq!(text(&rt), &is.0, "undo of the row of {:?}", act);
                rt.key(primary('z'));
                settle(&mut rt);
                prop_assert_eq!(text(&rt), &was.0, "undo of {:?}", act);
                continue;
            }
            prop_assert_eq!(&place(&rt).0, &was.0, "undo of {:?}", act);
            prop_assert_eq!(&place(&rt), &was, "undo of {:?}", act);
            rt.key(primary('y'));
            settle(&mut rt);
            prop_assert_eq!(&place(&rt), &is, "redo of {:?} in {:?}", act, was);
        }
    }
}
