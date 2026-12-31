//! The same for the cells of a matrix and the like.

use std::cmp::Ordering;

use nagira_markdown::tex::{BoxName, Tex};

use super::{has_empty_box, is_same_picture, look, open, places};
use crate::math::Rect;
use crate::math::engine::draw;

#[test]
fn each_cell_has_its_place() {
    let tex = r"\begin{pmatrix} a & \\ c & d \end{pmatrix}";
    let (picture, places) = open(tex, true).expect("it is drawn");
    let square = r"\begin{pmatrix} a & \square\\ c & d \end{pmatrix}";
    let square = draw(square, true, look()).expect("it is drawn");
    assert!(is_same_picture(&picture, &square));
    // The first box is all of it.
    let boxes = places.expect("it has places").boxes;
    let [_, a, empty, c, d] = boxes[..] else {
        panic!("{boxes:?}");
    };
    let is_left = |one: Rect, other: Rect| one.right < other.left;
    let is_above = |one: Rect, other: Rect| one.bottom < other.top + 0.2;
    assert!(is_left(a, empty) && is_left(c, d));
    assert!(is_above(a, c) && is_above(empty, d));
    assert!(empty.right - empty.left > 0.3);
}

/// The caret can be in such a cell, but nothing says where it is.
#[test]
fn a_cell_in_which_nothing_is_drawn_is_in_its_row_and_column() {
    for cell in [r"\color{red}", r"\color{red}{}", r"\big.", r"\mathrel{\,}"] {
        let tex = format!(r"\begin{{matrix}}a&b\\{cell}&c\end{{matrix}}");
        let (read, places) = places(&tex);
        let cells = &read.parts()[0].boxes;
        let [a, b, empty, c] = [0, 1, 2, 3].map(|cell: usize| places.boxes[cells[cell].index()]);
        assert!(
            empty.top > a.top && empty.left < b.left,
            "{cell}: {empty:?}"
        );
        assert!(
            (empty.top - c.top).abs() < 0.2 && (empty.bottom - c.bottom).abs() < 0.2,
            "{cell}: {empty:?} {c:?}"
        );
    }
}

/// Nothing is drawn in the rows with a color here.
#[test]
fn a_row_in_which_nothing_is_drawn_is_between_the_others() {
    for rows in [
        r"a\\\color{red}\\b",
        r"\color{red}\\\color{red}\\b",
        r"a\\\color{red}\\\big.",
        r"a&b\\\color{red}&\color{red}\\c&d",
    ] {
        let (read, places) = places(&format!(r"x\begin{{matrix}}{rows}\end{{matrix}}"));
        let cells = read.parts()[1].boxes.iter();
        let cells: Vec<_> = cells.map(|id| places.boxes[id.index()]).collect();
        let count = cells.len() / 3;
        for column in 0..count {
            let cells = [0, 1, 2].map(|row| cells[row * count + column]);
            let is_below = |one: Rect, other: Rect| {
                let middle = |cell: Rect| f32::midpoint(cell.top, cell.bottom);
                middle(other) - middle(one) > 0.5 && (other.left - one.left).abs() < 0.2
            };
            assert!(
                is_below(cells[0], cells[1]) && is_below(cells[1], cells[2]),
                "{rows}: {cells:?}"
            );
            assert!(
                cells.iter().all(|cell| cell.bottom - cell.top < 1.1),
                "{rows}: {cells:?}"
            );
        }
    }
}

/// The rows are around the middle of the picture then.
#[test]
fn a_grid_in_which_nothing_is_drawn_has_its_cells_in_the_picture() {
    for tex in [
        r"\begin{cases}\big.\\\big.\end{cases}",
        r"\begin{pmatrix}\big.&\big.\\\color{red}\\\big.\end{pmatrix}",
        r"x\begin{matrix}\big.\\\big.\\\big.\\\big.\end{matrix}",
        r"\frac{a}{b}\begin{matrix}\big.\\\big.\end{matrix}",
    ] {
        let (picture, places) = open(tex, true).unwrap_or_else(|why| panic!("{tex}: {why}"));
        let places = places.unwrap_or_else(|| panic!("{tex} has no places"));
        let read = Tex::read(tex).expect("it is read");
        let boxes = read.boxes().iter().zip(&places.boxes);
        let cells = boxes.filter(|(within, _)| matches!(within.name, BoxName::Cell { .. }));
        for (_, cell) in cells {
            assert!(
                -picture.size.ascent - 0.1 < cell.top && cell.bottom < picture.size.descent + 0.1,
                "{tex}: {cell:?} is not in {:?}",
                picture.size
            );
        }
    }
}

/// Such a column is before the widest cell of the next one, and not within it.
#[test]
fn a_column_in_which_nothing_is_drawn_is_beside_the_others() {
    for (rows, column) in [
        (r"\big.&a\\\big.&a+b+c+d", 0),
        (r"a&\big.&b\\a+b+c+d&\big.&b", 1),
        (r"a&\big.\\a+b+c+d&\big.", 1),
    ] {
        let (read, places) = places(&format!(r"\begin{{matrix}}{rows}\end{{matrix}}"));
        let cells = &read.parts()[0].boxes;
        let cells: Vec<_> = cells.iter().map(|id| places.boxes[id.index()]).collect();
        let rows_of_cells = || cells.chunks(cells.len() / 2);
        for (own, row) in rows_of_cells().flat_map(|own| rows_of_cells().map(move |row| (own, row)))
        {
            let x = own[column].left;
            let is_beside = row[..column].iter().all(|cell| cell.right < x + 0.01)
                && row[column + 1..].iter().all(|cell| x < cell.left + 0.01);
            assert!(is_beside, "{rows}: {cells:?}");
        }
    }
}

/// Whatever cells of three rows and columns are drawn, each other one is in its row and column, and in the picture.
#[test]
fn each_cell_in_which_nothing_is_drawn_is_in_its_row_and_column() {
    const DRAWN: [&str; 9] = [
        "a",
        "a+b+c",
        "b",
        r"\frac{a}{b}",
        "c",
        "a+b",
        "c",
        "a",
        "a+b+c",
    ];
    for is_drawn in 0..1_u32 << DRAWN.len() {
        let is_drawn = |cell: usize| is_drawn >> cell & 1 == 1;
        let mut tex = r"x+\begin{pmatrix}".to_owned();
        for (cell, own) in DRAWN.into_iter().enumerate() {
            tex += if is_drawn(cell) { own } else { r"\big." };
            tex += ["&", "&", r"\\"][cell % 3];
        }
        tex.truncate(tex.len() - 2);
        tex += r"\end{pmatrix}";
        let (picture, places) = open(&tex, true).unwrap_or_else(|why| panic!("{tex}: {why}"));
        let boxes = places
            .unwrap_or_else(|| panic!("{tex} has no places"))
            .boxes;
        let read = Tex::read(&tex).expect("it is read");
        let grid = read.parts().iter().find(|part| part.boxes.len() == 9);
        let cells = &grid.expect("a grid").boxes;
        let cells: Vec<_> = cells.iter().map(|id| boxes[id.index()]).collect();
        let middle = |cell: usize| f32::midpoint(cells[cell].top, cells[cell].bottom);
        for cell in (0..9).filter(|&cell| !is_drawn(cell)) {
            let own = cells[cell];
            let is_in_picture =
                -picture.size.ascent - 0.1 < own.top && own.bottom < picture.size.descent + 0.1;
            assert!(is_in_picture, "{tex}: cell {cell} of {cells:?}");
            for other in 0..9 {
                let is_in_row = match (other / 3).cmp(&(cell / 3)) {
                    Ordering::Less => middle(other) + 0.3 < middle(cell),
                    Ordering::Equal => (middle(other) - middle(cell)).abs() < 0.3,
                    Ordering::Greater => middle(cell) + 0.3 < middle(other),
                };
                let is_in_column = match (other % 3).cmp(&(cell % 3)) {
                    Ordering::Less => cells[other].right < own.left + 0.01,
                    Ordering::Equal => true,
                    Ordering::Greater => own.left < cells[other].left + 0.01,
                };
                assert!(
                    is_in_row && is_in_column,
                    "{tex}: cells {cell} and {other} of {cells:?}"
                );
            }
        }
    }
}

#[test]
fn grids_among_other_parts_have_places() {
    for tex in [
        r"\left(\begin{array}{cc}a&b\\c&d\end{array}\right)^2 + \begin{vmatrix}a&b\\c&d\end{vmatrix}_i",
        r"\begin{aligned}a&=b+c\\x&-1=\dots,\\f'&\colon y\end{aligned}",
        r"f(x) = \begin{cases}x^2&\text{if }x>0\\[2pt]-x&\text{else}\end{cases}",
        r"\begin{pmatrix}a_{11}&\cdots&a_{1n}\\\vdots&\ddots&\vdots\\a_{m1}&\cdots&a_{mn}\end{pmatrix}",
        r"\begin{matrix}a&\begin{smallmatrix}b\\c\end{smallmatrix}\\\frac{\begin{matrix}x\end{matrix}}{2}&\,\end{matrix}",
        r"\mathbf{\begin{matrix}a&b\end{matrix}^2} {\bf \begin{matrix}\bf a&b\end{matrix}}",
        r"\begin{matrix}\displaystyle\sum_i^n i&\sum_i^n i\\\color{red}a&b\end{matrix}",
    ] {
        assert!(
            !has_empty_box(&Tex::read(tex).expect("it is read")),
            "{tex}"
        );
        for is_display in [true, false] {
            let (picture, places) =
                open(tex, is_display).unwrap_or_else(|why| panic!("{tex}: {why}"));
            assert!(places.is_some(), "{tex} has no places");
            let plain = draw(tex, is_display, look()).unwrap_or_else(|why| panic!("{tex}: {why}"));
            assert!(is_same_picture(&picture, &plain), "{tex}");
        }
    }
}

/// It is where its box is, and not at the left of the formula.
#[test]
fn a_grid_in_which_nothing_is_drawn_is_in_its_box() {
    for tex in [
        r"a+b+c+\sqrt{\begin{matrix}\big.&\big.\end{matrix}}",
        r"\begin{matrix}a+b+c&\begin{matrix}\big.&\big.\end{matrix}\\a&b\end{matrix}",
    ] {
        let (read, places) = places(tex);
        let grid = read.parts().iter().rfind(|part| {
            let cells = &tex[part.range.start as usize..part.range.end as usize];
            cells == r"\begin{matrix}\big.&\big.\end{matrix}"
        });
        let grid = grid.expect("the grid");
        let around = places.boxes[grid.within.index()];
        assert!(around.left > 3.0, "{tex}: {around:?}");
        for id in &grid.boxes {
            let cell = places.boxes[id.index()];
            let is_within = around.left - 0.01 < cell.left && cell.right < around.right + 0.01;
            assert!(is_within, "{tex}: {cell:?} is not in {around:?}");
        }
    }
}
