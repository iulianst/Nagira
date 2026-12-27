use super::GridEdit::{self, ColumnLeft, ColumnRight, DeleteColumn, DeleteRow, RowAbove, RowBelow};
use super::change_grid;
use crate::tex::edit::tests::shown;
use crate::tex::{BoxName, Deletion, Place, Tex, delete, type_sign};

/// The TeX and the place at the `¦` of `marked`, which is in a cell or in a box within one.
fn at_caret(marked: &str) -> (String, Tex, Place) {
    let at = marked.find('¦').expect("a caret") as u32;
    let tex = marked.replace('¦', "");
    let read = Tex::read(&tex).unwrap_or_else(|| panic!("{tex} is not read"));
    let place = read.places().filter(|place| place.at == at).last();
    let place = place.unwrap_or_else(|| panic!("no place at {marked}"));
    (tex, read, place)
}

fn changed(marked: &str, edit: GridEdit) -> Option<String> {
    let (tex, read, place) = at_caret(marked);
    let edited = change_grid(&tex, &read, place, edit)?;
    Some(shown(&tex, &edited).0)
}

/// Each edit at the `¦` with what it makes. `name` is the environment around the rows.
#[track_caller]
fn check(name: &str, before: &str, rows: &[(GridEdit, &str)]) {
    let grid = |rows: &str| format!(r"\begin{{{name}}}{rows}\end{{{name}}}");
    for &(edit, after) in rows {
        assert_eq!(
            changed(&grid(before), edit),
            Some(grid(after)),
            "{before:?} {edit:?}"
        );
    }
}

#[test]
fn rows_and_columns_of_a_matrix() {
    check(
        "pmatrix",
        r" ¦a & b \\ c & d ",
        &[
            (RowBelow, r" a & b \\ ¦& \\ c & d "),
            (RowAbove, r" ¦& \\ a & b \\ c & d "),
            (ColumnRight, r" a & ¦& b \\ c & & d "),
            (ColumnLeft, r" ¦& a & b \\ & c & d "),
            (DeleteRow, r" ¦c & d "),
            (DeleteColumn, r" ¦b \\ d "),
        ],
    );
    check(
        "pmatrix",
        r" a & b \\ c & ¦d ",
        &[
            (RowBelow, r" a & b \\ c & d \\ & ¦"),
            (RowAbove, r" a & b \\ & ¦\\ c & d "),
            (ColumnRight, r" a & b & \\ c & d & ¦"),
            (ColumnLeft, r" a & & b \\ c & ¦& d "),
            (DeleteRow, r" a & ¦b "),
            (DeleteColumn, r" a \\ ¦c "),
        ],
    );
}

#[test]
fn a_grid_without_blanks() {
    check(
        "matrix",
        r"a&b\\c&¦d",
        &[
            (RowBelow, r"a&b\\c&d\\&¦"),
            (RowAbove, r"a&b\\&¦\\c&d"),
            (ColumnRight, r"a&b&\\c&d&¦"),
            (ColumnLeft, r"a&&b\\c&¦&d"),
            (DeleteRow, r"a&¦b"),
            (DeleteColumn, r"a\\¦c"),
        ],
    );
}

#[test]
fn what_a_button_puts_in_grows_like_it_is_written() {
    check(
        "pmatrix",
        r" & \\ & ¦",
        &[
            (RowBelow, r" & \\ & \\ & ¦"),
            (ColumnRight, r" & & \\ & & ¦"),
            (ColumnLeft, r" & & \\ & ¦& "),
            (DeleteRow, r" & ¦"),
            (DeleteColumn, r" \\ ¦\\"),
        ],
    );
}

#[test]
fn each_row_on_its_own_line() {
    for end in ["\n", "\r\n"] {
        let lines = |tex: &str| tex.replace('\n', end);
        let check = |before: &str, rows: &[(GridEdit, &str)]| {
            for &(edit, after) in rows {
                check("cases", &lines(before), &[(edit, &lines(after))]);
            }
        };
        check(
            "\n  a & b \\\\\n  c & ¦d\n",
            &[
                (RowBelow, "\n  a & b \\\\\n  c & d \\\\\n  & ¦\n"),
                (RowAbove, "\n  a & b \\\\\n  & ¦\\\\\n  c & d\n"),
                (ColumnRight, "\n  a & b & \\\\\n  c & d & ¦\n"),
                (ColumnLeft, "\n  a & & b \\\\\n  c & ¦& d\n"),
                (DeleteRow, "\n  a & ¦b\n"),
                (DeleteColumn, "\n  a \\\\\n  ¦c\n"),
            ],
        );
        check(
            "\n  ¦a & b \\\\\n  c & d\n",
            &[
                (RowBelow, "\n  a & b \\\\\n  ¦& \\\\\n  c & d\n"),
                (RowAbove, "\n  ¦& \\\\\n  a & b \\\\\n  c & d\n"),
                (ColumnLeft, "\n  ¦& a & b \\\\\n  & c & d\n"),
                (DeleteRow, "\n  ¦c & d\n"),
                (DeleteColumn, "\n  ¦b \\\\\n  d\n"),
            ],
        );
        // The first one stands beside the `\begin`.
        check(
            "¦a & b\\\\\n c & d",
            &[(RowBelow, "a & b\\\\\n ¦& \\\\\n c & d")],
        );
    }
}

#[test]
fn a_line_break_behind_the_last_row() {
    check(
        "matrix",
        "\n a & b \\\\\n c & ¦d \\\\\n",
        &[
            (RowBelow, "\n a & b \\\\\n c & d \\\\\n & ¦\\\\\n"),
            (DeleteRow, "\n a & ¦b \\\\\n"),
            (ColumnRight, "\n a & b & \\\\\n c & d & ¦\\\\\n"),
        ],
    );
    // Without a `&`, a last row needs one, or the engine leaves it out.
    check("matrix", r" ¦a ", &[(RowBelow, r" a \\ ¦\\ ")]);
    check("matrix", "\n ¦a\n", &[(RowBelow, "\n a \\\\\n ¦\\\\\n")]);
    check("matrix", r" a \\ \\ ¦b ", &[(DeleteRow, r" a \\ ¦\\ ")]);
    check("matrix", r" a \\ ¦\\ ", &[(DeleteRow, r" ¦a \\ ")]);
}

#[test]
fn comments_stay_with_their_rows() {
    let grid = "\n a & b \\\\ % one\n c & ¦d % two\n";
    check(
        "matrix",
        grid,
        &[
            (RowBelow, "\n a & b \\\\ % one\n c & d \\\\ % two\n & ¦\n"),
            (RowAbove, "\n a & b \\\\ % one\n & ¦\\\\\n c & d % two\n"),
            (ColumnRight, "\n a & b & \\\\ % one\n c & d & % two\n¦"),
            (ColumnLeft, "\n a & & b \\\\ % one\n c & ¦& d % two\n"),
            (DeleteRow, "\n a & ¦b % one\n"),
            (DeleteColumn, "\n a \\\\ % one\n ¦c % two\n"),
        ],
    );
    check(
        "matrix",
        "\n ¦a & b \\\\ % one\n c & d % two\n",
        &[
            (RowBelow, "\n a & b \\\\ % one\n ¦& \\\\\n c & d % two\n"),
            (DeleteRow, "\n ¦c & d % two\n"),
        ],
    );
    // One on the line above is of the row below it.
    check(
        "matrix",
        "\n % one\n ¦a \\\\\n % two\n b\n",
        &[
            (RowAbove, "\n ¦\\\\\n % one\n a \\\\\n % two\n b\n"),
            (DeleteRow, "\n % two\n ¦b\n"),
        ],
    );
    // This one ends the last line, or it would hide the `\end`.
    check("matrix", "a \\\\ % one\n ¦b", &[(DeleteRow, "¦a % one\n")]);
    check(
        "matrix",
        "a % one\n & ¦b % two\n",
        &[(DeleteColumn, "¦a % one\n  % two\n")],
    );
    // The last row has only this cell, so it goes with the comment above it.
    check(
        "matrix",
        "\n ¦a & b \\\\\n % one\n c\n",
        &[(DeleteColumn, "\n ¦b \\\\\n")],
    );
    check(
        "matrix",
        "\n ¦a & b \\\\\n % one\n c % two\n",
        &[(DeleteColumn, "\n ¦b \\\\\n")],
    );
    // It is of the row above.
    check(
        "matrix",
        "a \\\\% one\n[2pt] ¦b ",
        &[(DeleteRow, "¦a % one\n ")],
    );
}

#[test]
fn both_kinds_of_line_breaks_stay() {
    check(
        "matrix",
        "a & % c\n¦b\r\n",
        &[(RowBelow, "a & % c\nb \\\\ &¦\r\n")],
    );
}

#[test]
fn rows_of_different_length() {
    check(
        "matrix",
        r" a & ¦b & c \\ d \\ e & f ",
        &[
            (ColumnRight, r" a & b & ¦& c \\ d \\ e & f & "),
            (ColumnLeft, r" a & ¦& b & c \\ d \\ e & & f "),
            (DeleteColumn, r" a & ¦c \\ d \\ e "),
            // A new one has all columns.
            (RowBelow, r" a & b & c \\ & ¦& \\ d \\ e & f "),
        ],
    );
    check(
        "matrix",
        r" ¦a & b \\ c \\ d & e \\ f ",
        &[(DeleteColumn, r" ¦b \\ \\ e \\ ")],
    );
}

#[test]
fn the_room_below_a_row_goes_with_it() {
    check(
        "matrix",
        r"¦a & b \\[2pt] c & d",
        &[
            (RowBelow, r"a & b \\[2pt] ¦& \\ c & d"),
            (DeleteRow, r" ¦c & d"),
            (ColumnRight, r"a & ¦& b \\[2pt] c & & d"),
        ],
    );
    // A `[` right behind the line break would begin such a room.
    check("matrix", r"¦[a]&b", &[(RowAbove, r"¦&\\ [a]&b")]);
    check("matrix", r"b&c\\¦a&[b]", &[(DeleteColumn, r"c\\ ¦[b]")]);
}

/// Right behind a line break it would begin the room below the row.
#[test]
fn a_bracket_in_the_next_row_stays_one() {
    for (before, after) in [
        (r"a\\¦b\\[2pt][c", r"a\\ ¦[c"),
        ("a\\\\% c\n¦b\\\\[2pt][c", "a\\\\% c\n ¦[c"),
        (r"¦b\\[2pt][c", r"¦[c"),
        // The line break behind it ends the comment then.
        ("a\\\\% c\n¦b\\\\\n[c", "a\\\\% c\n ¦[c"),
        ("a\\\\% c\n¦b\\\\ \n[c", "a\\\\% c\n ¦[c"),
    ] {
        check("matrix", before, &[(DeleteRow, after)]);
    }
    for (before, after) in [
        ("¦a\\\\% c\n&[b", "¦\\\\% c\n [b"),
        ("¦a\\\\% c\n&\n% d\n[b", "¦\\\\% c\n % d\n[b"),
        (r"¦a&[b", r"¦[b"),
    ] {
        check("matrix", before, &[(DeleteColumn, after)]);
    }
}

#[test]
fn an_array_keeps_a_letter_for_each_column() {
    let array =
        |columns: &str, rows: &str| format!(r"x\begin{{array}}{{{columns}}}{rows}\end{{array}}^2");
    for (columns, edit, after, rows) in [
        ("lcr", ColumnRight, "lccr", r"a & b & ¦& c"),
        ("l c r", ColumnLeft, "l cc r", r"a & ¦& b & c"),
        ("lcr", DeleteColumn, "lr", r"a & ¦c"),
        ("lcr", RowBelow, "lcr", r"a & b & c\\ & ¦& "),
    ] {
        let made = changed(&array(columns, r"a & ¦b & c"), edit);
        assert_eq!(made, Some(array(after, rows)), "{edit:?}");
    }
}

#[test]
fn the_last_row_or_column_takes_the_grid_along() {
    for (before, edit) in [
        (r"x+\begin{matrix}a & ¦b\end{matrix}", DeleteRow),
        (r"x+\begin{matrix}a \\ ¦b\end{matrix}", DeleteColumn),
        (r"x+\begin{matrix}a \\ ¦b\\\end{matrix}", DeleteColumn),
        (r"x+\begin{matrix}¦\end{matrix}", DeleteColumn),
    ] {
        assert_eq!(changed(before, edit).as_deref(), Some("x+¦"), "{before}");
    }
}

#[test]
fn the_innermost_grid_is_changed() {
    let grid = |inner: &str| {
        format!(r"\begin{{matrix}} a & \begin{{cases}}{inner}\end{{cases}} \\ b & c \end{{matrix}}")
    };
    assert_eq!(
        changed(&grid(r" x & \frac{¦y}{2} "), DeleteColumn),
        Some(grid(r" ¦x "))
    );
    assert_eq!(
        changed(&grid(r" x & \frac{¦y}{2} "), RowBelow),
        Some(grid(r" x & \frac{y}{2} \\ & ¦"))
    );
    assert_eq!(
        changed(
            &grid(" x ")
                .replace("c }", "¦c }")
                .replace(r"c \end", r"¦c \end"),
            DeleteRow
        ),
        Some(r"\begin{matrix} a & ¦\begin{cases} x \end{cases} \end{matrix}".to_owned())
    );
}

#[test]
fn there_is_no_edit_without_cells() {
    for tex in [
        r"¦x",
        r"\frac{¦a}{b}",
        r"\begin{align}a & b\end{align}¦",
        r"\begin{matrix}a \cr b\end{matrix}¦",
    ] {
        for edit in [
            RowAbove,
            RowBelow,
            ColumnLeft,
            ColumnRight,
            DeleteRow,
            DeleteColumn,
        ] {
            assert_eq!(changed(tex, edit), None, "{tex} {edit:?}");
        }
    }
    let (tex, read, place) = at_caret(r"\begin{matrix}¦a\end{matrix}");
    let elsewhere = Place { at: 2, ..place };
    assert!(change_grid(&tex, &read, elsewhere, RowBelow).is_none());
    assert!(matches!(
        read.boxes()[place.within.index()].name,
        BoxName::Cell { row: 0, column: 0 }
    ));
}

/// Of an empty cell only the grid could go, and the other cells are of no use without it.
#[test]
fn backspace_in_an_empty_cell() {
    let pressed = |marked: &str, forward| {
        let (tex, read, place) = at_caret(marked);
        match delete(&tex, &read, place, forward) {
            Deletion::Edited(edited) => Some(shown(&tex, &edited).0),
            Deletion::Select(_) => panic!("{marked}: something is selected"),
            Deletion::Nothing => None,
        }
    };
    for forward in [false, true] {
        for tex in [
            r"x\begin{matrix} a & ¦\\ & \end{matrix}",
            r"\frac{\begin{cases}¦&a\end{cases}}{b}",
            r"\begin{cases}a\\{¦}\end{cases}",
            r"\begin{cases}a\\{ {¦}}\end{cases}",
            // Nor is there anything to see that could go.
            r"\begin{cases}{¦}&a\end{cases}",
            r"\begin{cases}{ {}}¦&a\end{cases}",
            r"\begin{cases}¦{}&a\end{cases}",
        ] {
            assert_eq!(pressed(tex, forward), None, "{tex}");
        }
        for tex in [
            r"x\begin{matrix} & ¦\\ & \end{matrix}",
            r"x\begin{matrix}¦\end{matrix}",
            // Without its braces the last row would be left out.
            r"x\begin{cases}¦\\{}\end{cases}",
            r"x\begin{cases}\\ {¦} \end{cases}",
            r"x\begin{cases}{¦}\\{}\end{cases}",
            r"x\begin{cases}{ {¦}}&{}\end{cases}",
        ] {
            assert_eq!(pressed(tex, forward).as_deref(), Some("x¦"), "{tex}");
        }
    }
    let one = pressed(r"\begin{matrix} a & b¦ \\ & \end{matrix}", false);
    assert_eq!(
        one.as_deref(),
        Some(r"\begin{matrix} a &  ¦\\ & \end{matrix}")
    );
    // Else the engine would leave the row out.
    let last = pressed(r"\begin{matrix} a \\ b¦ \end{matrix}", false);
    assert_eq!(
        last.as_deref(),
        Some(r"\begin{matrix} a \\ {¦} \end{matrix}")
    );
}

/// The blanks behind it are before the cell then, so the caret is behind them.
#[test]
fn the_first_sign_of_a_cell_goes_without_braces() {
    for (before, after) in [
        ("a¦ + b & c", " ¦+ b & c"),
        ("x & a¦ + b", "x &  ¦+ b"),
        ("x \\\\ a¦\n b", "x \\\\ \n ¦b"),
        ("a¦ % c\n b", " % c\n ¦b"),
        ("\\sqrt{¦} b", " ¦b"),
        ("\\frac{¦}{ a} b", " ¦a b"),
        // Else the `[` would begin the room below the row.
        ("x\\\\a¦[b]", "x\\\\{¦}[b]"),
    ] {
        let grid = |rows: &str| format!(r"\begin{{matrix}}{rows}\end{{matrix}}");
        let (tex, read, place) = at_caret(&grid(before));
        let Deletion::Edited(edited) = delete(&tex, &read, place, false) else {
            panic!("{before}: nothing goes");
        };
        assert_eq!(shown(&tex, &edited).0, grid(after), "{before}");
    }
}

#[test]
fn signs_typed_in_cells() {
    for (before, sign, after) in [
        (
            r"\begin{matrix} ¦& \\ & \end{matrix}",
            'a',
            r"\begin{matrix} a¦& \\ & \end{matrix}",
        ),
        (
            r"\begin{matrix} a& \\ & ¦\end{matrix}",
            'd',
            r"\begin{matrix} a& \\ & d¦\end{matrix}",
        ),
        (r"\begin{matrix}a\\¦\end{matrix}", 'x', ""),
        (
            r"\begin{matrix}a&b\\¦&\end{matrix}",
            '[',
            r"\begin{matrix}a&b\\{[}¦&\end{matrix}",
        ),
        (
            "\\begin{cases}\n a & ¦\n\\end{cases}",
            '&',
            "\\begin{cases}\n a & \\&¦\n\\end{cases}",
        ),
        // The letters behind a line break are no name.
        (
            r"\begin{matrix}a\\b¦\end{matrix}",
            'c',
            r"\begin{matrix}a\\bc¦\end{matrix}",
        ),
        (
            r"\begin{matrix}a\\\pi¦\end{matrix}",
            'c',
            r"\begin{matrix}a\\\pi c¦\end{matrix}",
        ),
        (
            "\\begin{smallmatrix}a\\\\¦\n\\end{smallmatrix}",
            'b',
            "\\begin{smallmatrix}a\\\\b¦\n\\end{smallmatrix}",
        ),
    ] {
        if after.is_empty() {
            // The engine has no row there.
            assert!(
                Tex::read(&before.replace('¦', "")).is_some_and(|read| read.boxes().len() == 2)
            );
            continue;
        }
        let (tex, read, place) = at_caret(before);
        let edited = type_sign(&tex, &read, place, sign).expect("it can be typed");
        assert_eq!(shown(&tex, &edited).0, after, "{before}");
    }
}

/// It ends a line for Markdown, but not a comment for the engine.
#[test]
fn a_carriage_return_by_itself() {
    check(
        "matrix",
        "\r a & ¦b \\\\\r c & d \\\\\r e & f\r",
        &[
            (RowBelow, "\r a & b \\\\\r & ¦\\\\\r c & d \\\\\r e & f\r"),
            (DeleteRow, "\r c & ¦d \\\\\r e & f\r"),
            (DeleteColumn, "\r ¦a \\\\\r c \\\\\r e\r"),
        ],
    );
    let both = "\\begin{matrix}¦a \\\\ % one\n\r b\\end{matrix}";
    assert_eq!(changed(both, RowBelow), None);
}

/// Only in a code block of math, since it ends a formula elsewhere.
#[test]
fn an_empty_line_that_is_there_stays() {
    check("smallmatrix", "a¦%\n\n", &[(RowBelow, "a \\\\%\n¦\n")]);
    // The blank of the new row is on it then.
    check(
        "smallmatrix",
        "a\\\\ b¦%\n\n",
        &[(RowBelow, "a\\\\ b\\\\%\n ¦\n")],
    );
}
