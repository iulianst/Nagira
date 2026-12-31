//! The caret in drawn formulas: with places made by hand, and with those of the engine.

use nagira_markdown::tex::{BoxId, Place, Tex};
use rune::{Cx, Runtime, TextEdit, TextGeometryLine, TextStyle, text_input};

use super::{Caret, beside, caret, hit, lines};
use crate::math::{Places, Rect, has_letters, places_of};
use crate::tests::helpers::env;

fn rect([left, top, right, bottom]: [f32; 4]) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

/// The place `index` of `read`.
fn nth(read: &Tex, index: usize) -> Place {
    read.places().nth(index).expect("it has so many places")
}

/// `x^2`: the letter is one em wide, the power half of one.
fn squared() -> (Tex, Places) {
    let read = Tex::read("x^2").expect("it is read");
    let power = rect([1.0, -0.9, 1.5, -0.4]);
    let places = Places {
        parts: vec![Some(rect([0.0, -0.5, 1.0, 0.0])), Some(power), Some(power)],
        boxes: vec![rect([0.0, -0.9, 1.5, 0.25]), power],
    };
    (read, places)
}

#[test]
fn the_two_carets_of_x_squared() {
    let (read, places) = squared();
    let all: Vec<_> = read
        .places()
        .map(|place| (place.at, place.within.index()))
        .collect();
    assert_eq!(all, [(0, 0), (1, 0), (2, 1), (3, 1), (3, 0)]);
    let carets = [
        (0.0, -0.9),
        (1.0, -0.9),
        (1.0, -0.9),
        (1.5, -0.9),
        (1.5, -0.9),
    ];
    let heights = [1.15, 1.15, 0.5, 0.5, 1.15];
    for (index, ((x, top), height)) in carets.into_iter().zip(heights).enumerate() {
        let Caret {
            x: own,
            top: own_top,
            height: own_height,
        } = caret(&read, &places, nth(&read, index));
        assert_eq!((own, own_top), (x, top), "{index}");
        assert!((own_height - height).abs() < 1e-5, "{index}");
    }
}

#[test]
fn between_two_boxes() {
    let tex = r"\frac{a}{b}";
    let (read, places) = open(tex);
    let up = beside(&read, &places, nth(&read, 3), true, 0.0);
    let numerator = nth(&read, 2);
    assert_eq!(numerator.at, 7, "behind the a");
    assert!(caret(&read, &places, numerator).top < caret(&read, &places, nth(&read, 3)).top);
    assert_eq!(up, Some(nth(&read, 1)));
    assert_eq!(beside(&read, &places, numerator, true, 0.0), None);
    let down = beside(&read, &places, numerator, false, 9.0);
    assert_eq!(down, Some(nth(&read, 4)));
}

#[test]
fn up_and_down_stay_in_the_column() {
    let (read, places) = open(r"\begin{matrix}a&b\\c&d\end{matrix}");
    let cells = &read.parts()[0].boxes;
    let place = |cell: usize| {
        let mut all = read.places();
        all.find(|place| place.within == cells[cell])
            .expect("a place")
    };
    for (from, to) in [(0, 2), (1, 3)] {
        let x = caret(&read, &places, place(from)).x;
        let down = beside(&read, &places, place(from), false, x);
        assert_eq!(down.map(|place| place.within), Some(cells[to]));
        let up = beside(&read, &places, place(to), true, x);
        assert_eq!(up.map(|place| place.within), Some(cells[from]));
    }
}

/// Some usual TeX, each with a box, a blank or a comment, and a wide letter.
const USUAL: &[&str] = &[
    "",
    "x",
    "x^2",
    "a + b",
    r"\frac{a}{b+1}",
    r"\sqrt[3]{x} y",
    "x'_i + y_i^{n+1}",
    r"\sum_{i=1}^{n} i",
    r"\left( \frac{1}{2} \right)",
    r"\text{for all } x",
    r"\frac{}{}",
    "a % b\n + c",
    r"\begin{pmatrix} a & \\ c & d \end{pmatrix}",
    "日 x",
];

/// What of [`USUAL`] can be drawn on this machine.
fn usual() -> impl Iterator<Item = &'static str> {
    USUAL.iter().copied().filter(|tex| has_letters(tex))
}

fn open(tex: &str) -> (Tex, Places) {
    let read = Tex::read(tex).unwrap_or_else(|| panic!("{tex} is not read"));
    let places = places_of(tex).unwrap_or_else(|| panic!("{tex} has no places"));
    (read, places)
}

/// Where Rune takes the start of the byte for.
fn line_at(lines: &[TextGeometryLine], at: usize) -> &TextGeometryLine {
    let own = lines.iter().find(|line| line.range.contains(&at));
    own.or(lines.last()).expect("there are lines")
}

#[test]
fn lines_cover_all_bytes() {
    for tex in usual().filter(|tex| !tex.is_empty()) {
        let (read, places) = open(tex);
        for place in read.places() {
            for composed in ["", "に", "ab"] {
                let lines = lines(&read, &places, place, tex, composed, (16.0, 1.0));
                let mut shown = tex.to_owned();
                shown.insert_str(place.at as usize, composed);
                let mut end = 0;
                for line in &lines {
                    assert_eq!(line.range.start, end, "{tex}");
                    end = line.range.end;
                    let count = shown[line.range.clone()].chars().count();
                    assert_eq!(line.carets.len(), count + 1, "{tex}");
                }
                assert_eq!(end, shown.len(), "{tex}");
                let own = caret(&read, &places, place);
                let line = line_at(&lines, place.at as usize);
                let expected = [own.x, own.top + 1.0, own.height].map(|side| side * 16.0);
                let [_, top, _, height] = line.rect;
                assert_eq!([line.carets[0], top, height], expected, "{tex} {place:?}");
            }
        }
    }
}

#[test]
fn a_click_in_each_sign() {
    for tex in usual() {
        let (read, places) = open_any(tex);
        for (part, rect) in read.parts().iter().zip(&places.parts) {
            let Some(rect) = rect.filter(|_| part.boxes.is_empty()) else {
                continue;
            };
            let middle = f32::midpoint(rect.top, rect.bottom);
            let width = rect.right - rect.left;
            for (x, edge) in [
                (rect.left + width * 0.2, rect.left),
                (rect.right - width * 0.2, rect.right),
            ] {
                let place = hit(&read, &places, [x, middle]);
                assert_eq!(place.within, part.within, "{tex} {part:?}");
                // The scripts at a sign can be as wide as the sign.
                let away = (caret(&read, &places, place).x - edge).abs();
                assert!(away < width * 0.2 + 0.2, "{tex} {part:?} {place:?}");
            }
        }
    }
}

#[test]
fn a_click_in_each_empty_box() {
    for tex in [
        r"\frac{}{}",
        r"\sqrt[]{}",
        r"x^{}_{}",
        r"\begin{pmatrix} & \\ & \end{pmatrix}",
    ] {
        let (read, places) = open(tex);
        for (index, own) in read.boxes().iter().enumerate().skip(1) {
            let rect = places.boxes[index];
            let middle = [
                f32::midpoint(rect.left, rect.right),
                f32::midpoint(rect.top, rect.bottom),
            ];
            let place = hit(&read, &places, middle);
            assert_eq!(place.within.index(), index, "{tex} {own:?}");
        }
    }
}

/// Like [`open`], also for no TeX, which is not drawn.
fn open_any(tex: &str) -> (Tex, Places) {
    if tex.is_empty() {
        let places = Places {
            parts: Vec::new(),
            boxes: vec![rect([0.0, -0.75, 0.0, 0.25])],
        };
        return (Tex::read(tex).expect("it is read"), places);
    }
    open(tex)
}

#[test]
fn rune_agrees() {
    struct Shown {
        edit: TextEdit,
        lines: Vec<TextGeometryLine>,
    }
    let view = |s: &Shown, _: &mut Cx<Shown>| {
        text_input(&s.edit, TextStyle::new(16.0, 400.0))
            .key("field")
            .size(400.0, 100.0)
            .text_geometry(s.lines.clone())
            .on_edit(|s: &mut Shown| &mut s.edit)
    };
    for tex in usual() {
        let (read, places) = open_any(tex);
        for place in read.places() {
            let mut edit = TextEdit::new(tex);
            edit.set_caret(place.at as usize);
            edit.focused = true;
            let lines = lines(&read, &places, place, tex, "", (16.0, 2.0));
            let mut rt = Runtime::new(Shown { edit, lines }, view, (400.0, 100.0), env());
            rt.frame(0.0);
            let [x, y, _, height] = rt.ime_area.expect("the field has the keyboard");
            let own = caret(&read, &places, place);
            let expected = [own.x, own.top + 2.0, own.height].map(|side| side * 16.0);
            for (got, expected) in [x, y, height].into_iter().zip(expected) {
                assert!(
                    (got - expected).abs() <= 0.5,
                    "{tex} {place:?}: {got} {expected}"
                );
            }
        }
    }
}

#[test]
fn the_first_box_has_all() {
    let read = Tex::read("x").expect("it is read");
    assert_eq!(nth(&read, 0).within, BoxId::ALL);
}
