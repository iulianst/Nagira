//! Compares two drawings of a formula.

use std::mem;

use ratex_types::{DisplayItem, DisplayList, PathCommand};

/// How far apart, in em, two shapes can be that are at the same place.
const TOLERANCE: f64 = 1e-6;

/// Whether both have the same shapes at the same places, to a millionth of an em, whatever their colors. What has no size
/// cannot be seen and does not count.
pub(super) fn are_same(drawn: &DisplayList, marked: &DisplayList) -> bool {
    let sizes = |list: &DisplayList| [list.width, list.height, list.depth];
    let mut pairs = seen(drawn).zip(seen(marked));
    seen(drawn).count() == seen(marked).count()
        && are_near(&sizes(drawn), &sizes(marked))
        && pairs.all(|(one, other)| is_same(one, other))
}

/// The items that can be seen.
fn seen(list: &DisplayList) -> impl Iterator<Item = &DisplayItem> {
    list.items.iter().filter(|item| !is_point(item))
}

fn is_point(item: &DisplayItem) -> bool {
    matches!(item, DisplayItem::Line { width, thickness, .. } if *width == 0.0 && *thickness == 0.0)
}

fn are_near(some: &[f64], others: &[f64]) -> bool {
    let mut pairs = some.iter().zip(others);
    pairs.all(|(one, other)| (one - other).abs() <= TOLERANCE)
}

fn is_same(one: &DisplayItem, other: &DisplayItem) -> bool {
    use DisplayItem::{GlyphPath, Line, Path, Rect};
    let (one_place, other_place) = (numbers(one), numbers(other));
    let is_alike = match (one, other) {
        (
            GlyphPath {
                font, char_code, ..
            },
            GlyphPath {
                font: other_font,
                char_code: other_code,
                ..
            },
        ) => font == other_font && char_code == other_code,
        (Line { dashed, .. }, Line { dashed: other, .. }) => dashed == other,
        (Rect { .. }, Rect { .. }) => true,
        (
            Path { commands, fill, .. },
            Path {
                commands: others,
                fill: other_fill,
                ..
            },
        ) => {
            let mut pairs = commands.iter().zip(others);
            fill == other_fill
                && commands.len() == others.len()
                && pairs.all(|(one, other)| is_same_command(one, other))
        }
        _ => false,
    };
    is_alike && are_near(&one_place, &other_place)
}

/// Where an item is and how large.
fn numbers(item: &DisplayItem) -> [f64; 4] {
    match item {
        DisplayItem::GlyphPath { x, y, scale, .. } => [*x, *y, *scale, 0.0],
        DisplayItem::Line {
            x,
            y,
            width,
            thickness,
            ..
        } => [*x, *y, *width, *thickness],
        DisplayItem::Rect {
            x,
            y,
            width,
            height,
            ..
        } => [*x, *y, *width, *height],
        DisplayItem::Path { x, y, .. } => [*x, *y, 0.0, 0.0],
    }
}

fn is_same_command(one: &PathCommand, other: &PathCommand) -> bool {
    let numbers = |command: &PathCommand| match command {
        PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => [*x, *y, 0.0, 0.0, 0.0, 0.0],
        PathCommand::QuadTo { x1, y1, x, y } => [*x1, *y1, *x, *y, 0.0, 0.0],
        PathCommand::CubicTo {
            x1,
            y1,
            x2,
            y2,
            x,
            y,
        } => [*x1, *y1, *x2, *y2, *x, *y],
        PathCommand::Close => [0.0; 6],
    };
    mem::discriminant(one) == mem::discriminant(other) && are_near(&numbers(one), &numbers(other))
}
