//! Finds the parts of an open formula in its drawing: it is laid out a second time with a mark around each part, and
//! what is drawn has the color of its mark.
//!
//! The picture never comes from the marked drawing. Where that differs from the other one, there are no places.

mod copies;
mod grid;
mod same;

use std::mem;

use nagira_markdown::tex::{BoxId, BoxName, Part, PartId, PartKind, Tex};
use ratex_font::{FontId, font_and_metric_for_mathematical_alphanumeric, get_char_metrics};
use ratex_types::{Color, DisplayItem, DisplayList};

use self::copies::{Copies, Sharers, copies, mark_of_box, mark_of_part};
use self::same::are_same;
use super::borrowed::Borrowed;
use super::svg::{Bounds, bounds, katex_letter};
use super::weight::count_and_recolor;
use super::{check_length, check_weight, draw, laid_out, lay_out, painted, read as parsed};
use crate::math::{Bitmap, Look, Places, Rect};

/// The sign that the engine draws for a `'`.
const PRIME: u32 = 0x2032;

/// How far a box of letters reaches above and below its line at least, for the size of the letters. A caret is as tall.
const ABOVE: f64 = 0.75;
const BELOW: f64 = 0.25;

/// How far the middle of such a box is above its line.
const TO_MIDDLE: f64 = (ABOVE - BELOW) / 2.0;

/// Draws `tex` with a square in each empty box. `read` is what the reader makes of it.
///
/// There are no places if the reader does not know the TeX, and if the drawing with marks differs or fails.
#[cfg_attr(not(test), expect(dead_code, reason = "an open formula asks for it"))]
pub(in crate::math) fn draw_open(
    tex: &str,
    read: Option<&Tex>,
    is_display: bool,
    look: Look,
) -> Result<(Bitmap, Option<Places>), String> {
    let Some(read) = read else {
        return Ok((draw(tex, is_display, look)?, None));
    };
    check_length(tex)?;
    let copies = copies(tex, read);
    let paint = |tex: &str| {
        let (list, borrowed) = laid_out(tex, is_display)?;
        let (bitmap, left) = painted(&list, &borrowed, look)?;
        Ok((list, borrowed, bitmap, left))
    };
    let drawn = paint(&copies.drawn).or_else(|why: String| match copies.with_points() {
        // Empty text alone is nothing to draw, but it has a place.
        Some(tex) => paint(&tex).map_err(|_| why),
        None => Err(why),
    });
    let (list, borrowed, bitmap, left) = match drawn {
        Ok(drawn) => drawn,
        // A square cannot be everywhere, and many can be too much.
        Err(_) if copies.drawn != tex => return Ok((draw(tex, is_display, look)?, None)),
        Err(why) => return Err(why),
    };
    let places = marked(&copies.marked, is_display, &borrowed)
        .filter(|marked| copies.is_sure && are_same(&list, marked))
        .and_then(|marked| places(&marked, &borrowed, left, read, &copies));
    Ok((bitmap, places))
}

/// Lays out the copy with marks. `None` if it cannot be, such as one that is too deep.
fn marked(tex: &str, is_display: bool, borrowed: &Borrowed) -> Option<DisplayList> {
    let mut nodes = parsed(tex, is_display).ok()?;
    check_weight(count_and_recolor(&mut nodes)).ok()?;
    lay_out(&nodes, is_display, borrowed).ok()
}

/// From left, top to right, bottom, in em from the left of the picture and from the baseline.
type Sides = [f64; 4];

/// The baseline of a letter and its size.
type Line = (f64, f64);

/// A letter, line or shape.
#[derive(Clone, Copy)]
struct Drawn {
    sides: Sides,
    /// If it is a letter.
    line: Option<Line>,
    char_code: u32,
}

fn join(one: Option<Sides>, other: Option<Sides>) -> Option<Sides> {
    match (one, other) {
        (Some(one), Some(other)) => Some([
            one[0].min(other[0]),
            one[1].min(other[1]),
            one[2].max(other[2]),
            one[3].max(other[3]),
        ]),
        (one, other) => one.or(other),
    }
}

/// What is drawn, by the number of its mark.
struct ByMark(Vec<Vec<Drawn>>);

impl ByMark {
    fn new(list: &DisplayList, borrowed: &Borrowed, left: f64, count: usize) -> Self {
        let mut all = vec![Vec::new(); count];
        for item in &list.items {
            let Some((color, sides, size)) = sides_of(item, borrowed) else {
                continue;
            };
            if let Some(drawn) = all.get_mut(number_of(color)) {
                let [x0, y0, x1, y1] = sides;
                let (x0, x1) = (x0.min(x1) - left, x0.max(x1) - left);
                let (y0, y1) = (y0.min(y1) - list.height, y0.max(y1) - list.height);
                drawn.push(Drawn {
                    // The size of a line can be below zero.
                    sides: [x0, y0, x1, y1],
                    line: size.map(|(baseline, size)| (baseline - list.height, size)),
                    char_code: match item {
                        DisplayItem::GlyphPath { char_code, .. } => *char_code,
                        _ => 0,
                    },
                });
            }
        }
        Self(all)
    }

    /// Gives what is drawn in the mark of another part to those that it is of. Says whether all could be told from each
    /// other.
    fn share(&mut self, copies: &Copies) -> bool {
        for shared in &copies.shared {
            let mark = shared.mark as usize;
            match &shared.of {
                Sharers::Primes(of, count) => {
                    // The last ones, since the base can have some too.
                    let mut waiting = *count;
                    let all = mem::take(&mut self.0[mark]).into_iter().rev();
                    let (primes, mut own): (Vec<_>, Vec<_>) = all.partition(|drawn| {
                        let is_one = drawn.char_code == PRIME && waiting > 0;
                        waiting -= usize::from(is_one);
                        is_one
                    });
                    own.reverse();
                    self.0[mark] = own;
                    self.0[*of as usize].extend(primes);
                    if waiting > 0 {
                        return false;
                    }
                }
                Sharers::Signs(signs) => {
                    let all = mem::take(&mut self.0[mark]);
                    // The lines and shapes are of the part itself.
                    let (letters, mut own): (Vec<_>, Vec<_>) =
                        all.into_iter().partition(|drawn| drawn.line.is_some());
                    if signs.len() == letters.len() {
                        for (sign, letter) in signs.iter().zip(letters) {
                            self.0[*sign as usize].push(letter);
                        }
                    } else if let [only] = signs[..]
                        && !letters.is_empty()
                        && letters
                            .iter()
                            .all(|letter| letter.char_code == letters[0].char_code)
                    {
                        // A `\pmb` draws all twice.
                        self.0[only as usize].extend(letters);
                    } else if signs.is_empty() {
                        own.extend(letters);
                    } else {
                        return false;
                    }
                    self.0[mark].extend(own);
                }
            }
        }
        true
    }

    fn sides(&self, mark: u32) -> Option<Sides> {
        let all = self.0[mark as usize].iter();
        all.fold(None, |sum, drawn| join(sum, Some(drawn.sides)))
    }

    fn line(&self, mark: u32) -> Option<Line> {
        self.0[mark as usize].iter().find_map(|drawn| drawn.line)
    }
}

/// The number of the mark that has this color.
fn number_of(color: Color) -> usize {
    let [red, green, blue] =
        [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as usize);
    red << 16 | green << 8 | blue
}

/// The color and the sides of an item, y from the top of the formula. Of a letter it is the room that it takes, with its
/// baseline and its size.
fn sides_of(item: &DisplayItem, borrowed: &Borrowed) -> Option<(Color, Sides, Option<Line>)> {
    Some(match item {
        DisplayItem::GlyphPath {
            x,
            y,
            scale,
            font,
            char_code,
            color,
        } => {
            let [advance, height, depth] = size_of(font, *char_code, borrowed)?;
            let sides = [
                *x,
                y - height * scale,
                x + advance * scale,
                y + depth * scale,
            ];
            (*color, sides, Some((*y, *scale)))
        }
        DisplayItem::Line {
            x,
            y,
            width,
            thickness,
            color,
            ..
        } => {
            let half = thickness / 2.0;
            (*color, [*x, y - half, x + width, y + half], None)
        }
        DisplayItem::Rect {
            x,
            y,
            width,
            height,
            color,
        } => (*color, [*x, *y, x + width, y + height], None),
        DisplayItem::Path {
            x,
            y,
            commands,
            color,
            ..
        } => {
            let Bounds { x: across, y: down } = bounds(commands);
            if across.0 > across.1 {
                return None;
            }
            (
                *color,
                [x + across.0, y + down.0, x + across.1, y + down.1],
                None,
            )
        }
    })
}

/// How wide a letter is, and how far it reaches above and below the baseline, for a size of 1.
fn size_of(font: &str, char_code: u32, borrowed: &Borrowed) -> Option<[f64; 3]> {
    let letter = font_and_metric_for_mathematical_alphanumeric(char_code)
        .map_or(char_code, |(_, letter)| letter);
    let known = FontId::parse(font).and_then(|font| get_char_metrics(font, letter));
    if let Some(known) = known {
        return Some([known.width, known.height, known.depth]);
    }
    let of_font;
    let outline = if let Some(outline) = borrowed.get(char_code) {
        outline
    } else {
        of_font = katex_letter(font, char_code).ok().flatten()?;
        &of_font
    };
    let (bottom, top) = outline.bounds.y;
    let em = outline.units_per_em;
    Some([
        outline.advance / em,
        top.max(0.0) / em,
        (-bottom).max(0.0) / em,
    ])
}

/// Where all parts and boxes are in the marked drawing. `None` if some letters cannot be told from each other, since a
/// caret would stand at the wrong one.
fn places(
    list: &DisplayList,
    borrowed: &Borrowed,
    left: f64,
    read: &Tex,
    copies: &Copies,
) -> Option<Places> {
    let count = read.parts().len() + read.boxes().len() + 1;
    let mut drawn = ByMark::new(list, borrowed, left, count);
    if !drawn.share(copies) {
        return None;
    }
    let mut finder = Finder {
        read,
        drawn,
        parts: vec![None; read.parts().len()],
        boxes: vec![None; read.boxes().len()],
        lines: vec![None; read.boxes().len()],
        is_on_line: vec![false; read.boxes().len()],
    };
    finder.find_drawn();
    finder.fill_gaps();
    finder.make_room_for_carets();
    let rect = |[left, top, right, bottom]: Sides| {
        let [left, top, right, bottom] = [left, top, right, bottom].map(|side| side as f32);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    };
    Some(Places {
        parts: finder
            .parts
            .into_iter()
            .map(|sides| sides.map(rect))
            .collect(),
        boxes: finder
            .boxes
            .into_iter()
            .map(|sides| rect(sides.unwrap_or_default()))
            .collect(),
    })
}

struct Finder<'a> {
    read: &'a Tex,
    drawn: ByMark,
    parts: Vec<Option<Sides>>,
    boxes: Vec<Option<Sides>>,
    /// The line of a letter of each box.
    lines: Vec<Option<Line>>,
    /// Whether that letter stands on the line of its box, and not only in a part such as a fraction.
    is_on_line: Vec<bool>,
}

impl Finder<'_> {
    /// Joins what is drawn. What is inside comes later in both lists, so they are gone through from the end.
    fn find_drawn(&mut self) {
        for (number, within) in self.read.boxes().iter().enumerate().rev() {
            let mut sides = None;
            // That of a letter of its own, or else of one within its parts.
            let (mut line, mut inner_line) = (None, None);
            for &id in within.parts.iter().rev() {
                let part = &self.read.parts()[id.index()];
                let mark = mark_of_part(id);
                let inner = part.boxes.iter();
                let inner = inner.fold(None, |sum, id| join(sum, self.boxes[id.index()]));
                let own = join(self.drawn.sides(mark), inner);
                self.parts[id.index()] = own;
                sides = join(sides, own);
                let own_line = self.drawn.line(mark);
                let base = self.box_on_line(part);
                let inner = base.or(part.boxes.first().copied());
                let inner = inner.and_then(|id| self.lines[id.index()]);
                // The hat over a letter is one too, but is not on the line.
                let hatted = inner.filter(|_| own_line.is_some() && base.is_some());
                // Nor is a `'`.
                let standing = own_line.filter(|_| part.kind != PartKind::Scripts);
                line = hatted.or(standing).or(line);
                inner_line = inner.or(own_line).or(inner_line);
            }
            self.is_on_line[number] = line.is_some();
            line = line.or(inner_line);
            if sides.is_none() {
                let mark = mark_of_box(self.read, number);
                sides = self.drawn.sides(mark);
                // A point is on the line of the letters, but does not say their size.
                let point = sides.map(|[.., y]| (y, 1.0));
                line = self.drawn.line(mark).or(point);
                self.is_on_line[number] = line.is_some();
            }
            self.lines[number] = line;
            self.boxes[number] = sides;
        }
    }

    /// The box of `part` that stands on the line of the part, if there is one. What is over or under it does not.
    fn box_on_line(&self, part: &Part) -> Option<BoxId> {
        let name = |id: &BoxId| self.read.boxes()[id.index()].name;
        let mut boxes = part.boxes.iter().copied();
        boxes.find(|id| matches!(name(id), BoxName::Group | BoxName::Root | BoxName::Letters))
    }

    /// Gives a box in which nothing is found the place of its part. If that has none either, as with a `{\,}`, nothing is
    /// drawn, and the place has no width. It is on the line of what is around it.
    fn fill_gaps(&mut self) {
        // The box that has all is on the line of the formula.
        self.lines[0] = Some((0.0, 1.0));
        let mut owners = vec![None; self.boxes.len()];
        for (part, own) in self.read.parts().iter().zip(&self.parts) {
            for (index, id) in part.boxes.iter().enumerate() {
                owners[id.index()] = Some((part, index, *own));
            }
        }
        // What is around a box comes before it.
        for (number, owner) in owners.into_iter().enumerate() {
            if self.boxes[number].is_some() {
                continue;
            }
            if let Some((part, _, own)) = owner
                && self.fill_grid(part, own)
            {
                continue;
            }
            self.boxes[number] = Some(match owner {
                Some((part, _, Some(own))) if part.boxes.len() == 1 => own,
                Some((part, index, _)) => {
                    let [left, top, _, bottom] =
                        self.boxes[part.within.index()].unwrap_or_default();
                    let x = self.edge_before(part, index).unwrap_or(left);
                    [x, top, x, bottom]
                }
                None => Sides::default(),
            });
            if let Some((part, ..)) = owner {
                self.lines[number] = self.lines[part.within.index()];
            }
        }
    }

    /// Where the box `index` of `part` would begin: behind the box before it, or what is drawn before the part.
    fn edge_before(&self, part: &Part, index: usize) -> Option<f64> {
        if let Some(before) = index.checked_sub(1) {
            let before = self.boxes[part.boxes[before].index()];
            return before.map(|sides| sides[2]);
        }
        let siblings = &self.read.boxes()[part.within.index()].parts;
        let start = |id: &PartId| self.read.parts()[id.index()].range.start;
        let (before, behind) =
            siblings.split_at(siblings.partition_point(|id| start(id) < part.range.start));
        let own = |id: &PartId| self.parts[id.index()];
        let before = before.iter().rev().find_map(own);
        let next = || behind.iter().find_map(own);
        before
            .map(|sides| sides[2])
            .or_else(|| next().map(|sides| sides[0]))
    }

    /// Makes each box as high as a caret at least.
    fn make_room_for_carets(&mut self) {
        for (sides, line) in self.boxes.iter_mut().zip(&self.lines) {
            if let (Some([_, top, _, bottom]), Some((baseline, size))) = (sides, line) {
                *top = top.min(baseline - ABOVE * size);
                *bottom = bottom.max(baseline + BELOW * size);
            }
        }
    }
}

#[cfg(test)]
mod tests;
