//! Whether the engine has the same rows and cells in a grid as the reader, also once these are changed.

use nagira_core::ByteRange;
use nagira_markdown::tex::{
    BoxName,
    GridEdit::{self, ColumnLeft, ColumnRight, DeleteColumn, DeleteRow, RowAbove, RowBelow},
    Tex, change_grid, insert,
};
use proptest::prelude::*;
use ratex_parser::ParseNode;

use super::build::{flat, formulas, nodes, without_places};
use crate::math::engine::parse;

const NAMES: [&str; 10] = [
    "matrix",
    "pmatrix",
    "bmatrix",
    "Bmatrix",
    "vmatrix",
    "Vmatrix",
    "smallmatrix",
    "cases",
    "aligned",
    "array",
];

const EDITS: [GridEdit; 6] = [
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    DeleteRow,
    DeleteColumn,
];

/// The rows of the first grid in `nodes`.
fn rows(nodes: &[ParseNode]) -> Option<&Vec<Vec<ParseNode>>> {
    match nodes.first()? {
        ParseNode::Array { body, .. } => Some(body),
        ParseNode::LeftRight { body, .. } | ParseNode::Styling { body, .. } => rows(body),
        _ => None,
    }
}

/// What the engine has in each cell of the grid `tex`. `None` if it cannot read it.
fn cells_of_engine(tex: &str) -> Option<Vec<Vec<String>>> {
    let nodes = parse(tex).ok()?;
    let cell = |cell: &ParseNode| {
        let own = match cell {
            ParseNode::Styling { body, .. } => format!("{body:?}"),
            _ => format!("[{cell:?}]"),
        };
        flat(without_places(own))
    };
    let rows = rows(&nodes).unwrap_or_else(|| panic!("no grid in {nodes:?}"));
    let rows = rows.iter().map(|row| row.iter().map(cell).collect());
    Some(rows.collect())
}

/// The same with the cells of the reader, each read by the engine alone.
fn cells_of_reader(tex: &str, read: &Tex) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for &id in &read.parts()[0].boxes {
        let within = &read.boxes()[id.index()];
        let BoxName::Cell { column, .. } = within.name else {
            panic!("{tex} has no cells");
        };
        if column == 0 {
            rows.push(Vec::new());
        }
        let content = &tex[within.range.start as usize..within.range.end as usize];
        let nodes = nodes(content).unwrap_or_else(|| panic!("{content} cannot be read"));
        rows.last_mut().expect("a row").push(flat(nodes));
    }
    rows
}

/// Says whether both can read `tex`.
#[track_caller]
fn check(tex: &str) -> bool {
    let (Some(read), Some(mut engine)) = (Tex::read(tex), cells_of_engine(tex)) else {
        return false;
    };
    if engine.is_empty() {
        // The reader has a cell there, for the square and the caret.
        engine.push(vec!["[]".to_owned()]);
    }
    assert_eq!(cells_of_reader(tex, &read), engine, "{tex:?}");
    true
}

/// Checks `tex`, and each edit at each of its cells.
fn check_edits(tex: &str) -> bool {
    if !check(tex) {
        return false;
    }
    let read = Tex::read(tex).expect("it is read");
    for id in &read.parts()[0].boxes {
        let place = read.places().find(|place| place.within == *id);
        for edit in EDITS {
            let edited = change_grid(tex, &read, place.expect("a place"), edit);
            let edited = edited.unwrap_or_else(|| panic!("{tex:?} {edit:?} is not made"));
            let after = edited.made.apply(tex).expect("the edit fits");
            let is_gone = after.is_empty() || after == "{}";
            assert!(is_gone || check(&after), "{tex:?} {edit:?}: {after:?}");
        }
    }
    true
}

#[test]
fn the_engine_has_the_same_cells() {
    for name in NAMES {
        let columns = if name == "array" { "{l cr}" } else { "" };
        for rows in [
            "",
            " ",
            r"a&b\\c&d",
            r"a&b\\c&",
            r"a&b\\&",
            r"a\\",
            r"a\\\\",
            r"\\",
            r"\\\\",
            r"&",
            r"&\\",
            "a \\\\ % c\n",
            r"a\\{}",
            r"a\\[2pt]b",
            r"a\\ [b]",
            "a\\\\%c\n[2pt]b",
            r"a\\[ 1 pt ]b\\[1em]",
            r"a&b&c\\d\\e&f",
            "a % c\n & b % d\n \\\\ % e\n % f\n c",
            r"\text{a&b}",
        ] {
            let tex = format!(r"\begin{{{name}}}{columns}{rows}\end{{{name}}}");
            let is_read = !rows.contains(r"\text");
            assert_eq!(check_edits(&tex), is_read, "{tex}");
        }
    }
}

/// The engine has other cells here than what is written, or takes no sign behind the command. So the caret goes into none.
#[test]
fn a_grid_with_what_is_of_its_rows_is_one_piece() {
    let rows = |tex: &str| cells_of_engine(tex).map(|rows| rows.len());
    for (row, count) in [
        (r"\ce{A\\B}&c", Some(2)),
        (r"\ce{A_{2}\\B}&c", Some(2)),
        (r"a\\\ce{}", Some(1)),
        (r"a\\\ce{\ce{}}", Some(1)),
        (r"a\\\ce{a&}", Some(1)),
        (r"a\\\pu{{}/}", Some(1)),
        (r"a&b\notag", Some(1)),
        (r"a&b\notag x", None),
        (r"a&b\nonumber x\\c", None),
    ] {
        let tex = format!(r"\begin{{aligned}}{row}\end{{aligned}}");
        assert_eq!(rows(&tex), count, "{tex}");
        let read = Tex::read(&tex).expect("it is read");
        assert_eq!(read.boxes().len(), 1, "{tex}");
    }
}

/// All of a selection goes into the first cell, whatever rows its chemistry has.
#[test]
fn chemistry_is_put_into_one_cell() {
    for own in [
        r"\ce{(NH4)2SO4}",
        r"\ce{A\\B}",
        r"a\ce{A_{2}\\B}b",
        r"\displaystyle\ce{A\\B}",
        r"\notag\ce{A\\B}",
        r"\nonumber x",
    ] {
        let read = Tex::read(own).expect("it is read");
        let place = read.places().next().expect("a place");
        let all = ByteRange::new(0, own.len() as u32);
        for name in ["pmatrix", "cases", "aligned"] {
            let template = format!(r"\begin{{{name}}}¦ & ¦\\ ¦ & ¦\end{{{name}}}");
            let edited = insert(own, &read, place, Some(all), &template);
            let edited = edited.unwrap_or_else(|| panic!("{own} is not put into {name}"));
            let tex = edited.made.apply(own).expect("the edit fits");
            assert!(tex.contains(own), "{tex}");
            let engine = cells_of_engine(&tex).expect("it is drawn");
            let counts: Vec<_> = engine.iter().map(Vec::len).collect();
            assert_eq!(counts, [2, 2], "{tex}");
        }
    }
}

/// What the reader takes for plain chemistry has to be drawn, and in one cell, whatever its signs are.
#[test]
fn plain_chemistry_is_in_one_cell() {
    const SIGNS: &str = "A2v +-=<>^_(){}[].,*/";
    let mut texts = vec!["A".to_owned(), "2".to_owned(), "v".to_owned()];
    let mut count = 0;
    for _ in 0..3 {
        for text in &texts {
            for own in [r"\ce", r"\pu"] {
                let tex =
                    format!(r"\begin{{matrix}}{own}{{{text}}}&b\\{own}{{{text}}}\end{{matrix}}");
                let Some(read) = Tex::read(&tex) else {
                    // It has only one of two braces.
                    continue;
                };
                let of_row = |row: &Vec<_>| row.len();
                let engine = cells_of_engine(&tex);
                let engine = engine.map(|rows| rows.iter().map(of_row).collect::<Vec<_>>());
                assert_eq!(read.parts()[0].boxes.len(), 3, "{tex}");
                assert!(engine.is_none_or(|engine| engine == [2, 1]), "{tex}");
                count += 1;
            }
        }
        let signs = SIGNS.chars();
        let longer = signs.flat_map(|sign| texts.iter().map(move |text| format!("{text}{sign}")));
        texts = longer.collect();
    }
    assert!(count > 2_000, "only {count}");
}

fn grids() -> impl Strategy<Value = String> {
    let blank = || prop::sample::select(vec!["", "", " ", "\n ", " % c\n "]);
    let cell = prop_oneof![2 => formulas(1), 1 => Just(String::new())];
    let cell = (blank(), cell, blank())
        .prop_map(|(before, cell, behind)| [before, &cell, behind].concat());
    let gap = prop::sample::select(vec!["", "", "", "[2pt]", " [", "%c\n[1em]"]);
    let row = (prop::collection::vec(cell, 1..4), gap);
    let rows = prop::collection::vec(row, 1..4);
    (prop::sample::select(NAMES.to_vec()), rows, any::<bool>()).prop_map(
        |(name, rows, has_break)| {
            let count = rows.len();
            let rows = rows.into_iter().enumerate().map(|(index, (cells, gap))| {
                let line_break = if has_break || index + 1 < count {
                    [r"\\", gap].concat()
                } else {
                    String::new()
                };
                cells.join("&") + &line_break
            });
            let columns = if name == "array" { "{lcr}" } else { "" };
            format!(
                r"\begin{{{name}}}{columns}{}\end{{{name}}}",
                rows.collect::<String>()
            )
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn the_engine_has_the_same_cells_in_random_grids(tex in grids()) {
        check_edits(&tex);
    }
}
