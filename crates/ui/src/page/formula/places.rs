//! The caret in a drawn formula: where it stands, and which place a click or an arrow key means. All is in em, from the
//! left of the formula and from its baseline, as in [`Places`].

use std::ops::Range;

use nagira_markdown::tex::{BoxId, Part, PartId, PartKind, Place, Tex};
use rune::TextGeometryLine;

use crate::math::{Places, Rect};

/// How far the middles of two cells of one row can be from each other, in em.
const SAME_ROW: f32 = 0.3;

/// How far from a box a click still is in it, in em. The boxes are small.
const AT_EDGE: f32 = 0.05;

/// Where the caret stands. It is as tall as its box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Caret {
    pub(super) x: f32,
    pub(super) top: f32,
    pub(super) height: f32,
}

/// The caret at `place`.
pub(super) fn caret(read: &Tex, places: &Places, place: Place) -> Caret {
    let own = places.boxes[place.within.index()];
    Caret {
        x: edge(read, places, place).unwrap_or(f32::midpoint(own.left, own.right)),
        top: own.top,
        height: own.bottom - own.top,
    }
}

/// Which edge of a part the caret is at. `None` if nothing is drawn in its box.
fn edge(read: &Tex, places: &Places, place: Place) -> Option<f32> {
    let parts = &read.boxes()[place.within.index()].parts;
    let end = |id: &PartId| read.parts()[id.index()].range.end;
    let rect = |id: &PartId| places.parts[id.index()];
    let (before, behind) = parts.split_at(parts.partition_point(|id| end(id) <= place.at));
    let right = before.last().and_then(rect).map(|own| {
        let last = before[before.len() - 1];
        let has_base = read.parts()[last.index()].kind == PartKind::Scripts;
        let base = before.iter().rev().nth(1).filter(|_| has_base);
        let base = base.and_then(rect).map_or(own.right, |base| base.right);
        own.right.max(base)
    });
    right
        .or_else(|| behind.iter().find_map(rect).map(|next| next.left))
        .or_else(|| before.iter().rev().find_map(rect).map(|own| own.right))
}

/// The lines for the field that lies over the drawing, in points, with `em` of them for one em, from its left and from
/// `ascent` above the baseline. The field has `tex` with `composed` in it, at the caret, which is at `place`.
///
/// Each line begins with the caret of its first byte. The one at the caret is as tall as its box, whatever box ends or
/// begins at this byte too.
pub(super) fn lines(
    read: &Tex,
    places: &Places,
    place: Place,
    tex: &str,
    composed: &str,
    (em, ascent): (f32, f32),
) -> Vec<TextGeometryLine> {
    let line = |range: Range<usize>, count: usize, caret: Caret, right: f32| {
        let mut carets = vec![caret.x * em; count];
        carets.push(right * em);
        TextGeometryLine {
            range,
            rect: [
                caret.x * em,
                (caret.top + ascent) * em,
                (right - caret.x).max(0.0) * em,
                caret.height * em,
            ],
            carets,
        }
    };
    let own = caret(read, places, place);
    let at = place.at as usize;
    let mut cuts: Vec<u32> = read.places().map(|place| place.at).collect();
    let ends = |part: &Part| [part.range.start, part.range.end];
    cuts.extend(read.parts().iter().flat_map(ends));
    cuts.extend([0, place.at, tex.len() as u32]);
    cuts.sort_unstable();
    cuts.dedup();
    let mut stops = read.places().peekable();
    let mut parts = read.parts().iter().zip(&places.parts).peekable();
    let mut last = caret(
        read,
        places,
        Place {
            at: 0,
            within: BoxId::ALL,
        },
    );
    let mut out = Vec::with_capacity(cuts.len());
    for (index, &start) in cuts.iter().enumerate() {
        // Of the places and the parts that begin at one byte, the first is the outer one.
        while stops.next_if(|stop| stop.at < start).is_some() {}
        while parts
            .next_if(|(part, _)| part.range.start < start)
            .is_some()
        {}
        let part = parts.peek().filter(|(part, _)| part.range.start == start);
        let begins = if start == place.at {
            own
        } else if let Some(stop) = stops.peek().filter(|stop| stop.at == start) {
            caret(read, places, *stop)
        } else if let Some(rect) = part.and_then(|(_, rect)| **rect) {
            Caret {
                x: rect.left,
                top: rect.top,
                height: rect.bottom - rect.top,
            }
        } else {
            last
        };
        last = begins;
        let begin = start as usize;
        if begin == at && !composed.is_empty() {
            let range = at..at + composed.len();
            out.push(line(range, composed.chars().count(), begins, begins.x));
        }
        let shift = if begin >= at { composed.len() } else { 0 };
        let Some(&end) = cuts.get(index + 1) else {
            if begin == at {
                out.push(line(begin + shift..begin + shift, 0, begins, begins.x));
            }
            break;
        };
        let end = end as usize;
        let drawn = part.filter(|(part, _)| part.range.end as usize == end);
        let right = drawn
            .and_then(|(_, rect)| **rect)
            .map_or(begins.x, |rect| rect.right);
        let count = tex[begin..end].chars().count();
        out.push(line(begin + shift..end + shift, count, begins, right));
    }
    out
}

/// The place that a click at this point means: in the smallest box there, or in the nearest one.
pub(super) fn hit(read: &Tex, places: &Places, [x, y]: [f32; 2]) -> Place {
    let away = |rect: &Rect| {
        let across = (rect.left - x).max(x - rect.right).max(0.0);
        let away = across.hypot((rect.top - y).max(y - rect.bottom).max(0.0));
        (away - AT_EDGE).max(0.0)
    };
    let area = |rect: &Rect| (rect.right - rect.left) * (rect.bottom - rect.top);
    // Of two boxes of the same size, the inner one comes later.
    let nearest = places.boxes.iter().enumerate().rev().min_by(|a, b| {
        away(a.1)
            .total_cmp(&away(b.1))
            .then(area(a.1).total_cmp(&area(b.1)))
    });
    in_box(read, places, nearest.map_or(0, |(index, _)| index), x)
}

/// The place of a box that is nearest to `x`.
fn in_box(read: &Tex, places: &Places, index: usize, x: f32) -> Place {
    let away = |place: &Place| (caret(read, places, *place).x - x).abs();
    // Where two are at one edge, as before and behind the limits of a sum, it is the last one.
    let own: Vec<_> = read
        .places()
        .filter(|place| place.within.index() == index)
        .collect();
    let nearest = own
        .into_iter()
        .rev()
        .min_by(|a, b| away(a).total_cmp(&away(b)));
    // Each box has a place at its start.
    nearest.unwrap_or(Place {
        at: 0,
        within: BoxId::ALL,
    })
}

/// The place in the box above or below, the nearest one to `x`. Those are the other boxes of the part that the box is of,
/// or of a part around it: a caret goes from the denominator to the numerator, and not to a power beside the fraction.
pub(super) fn beside(
    read: &Tex,
    places: &Places,
    place: Place,
    is_up: bool,
    x: f32,
) -> Option<Place> {
    let mut within = place.within;
    loop {
        let part = read
            .parts()
            .iter()
            .find(|part| part.boxes.contains(&within))?;
        let from = places.boxes[within.index()];
        let far = |id: &BoxId| {
            let rect = places.boxes[id.index()];
            let middle = f32::midpoint(rect.top, rect.bottom);
            let down = if is_up {
                from.top - middle
            } else {
                middle - from.bottom
            };
            let across = (rect.left - x).max(x - rect.right).max(0.0);
            (down, across)
        };
        let others = part.boxes.iter().filter(|id| far(id).0 > 0.0);
        let nearest = others.min_by(|a, b| {
            let ((down, across), (other_down, other_across)) = (far(a), far(b));
            // The cells of one row are not all of the same height.
            if (down - other_down).abs() < SAME_ROW {
                across.total_cmp(&other_across)
            } else {
                down.total_cmp(&other_down)
            }
        });
        if let Some(id) = nearest {
            return Some(in_box(read, places, id.index(), x));
        }
        within = part.within;
    }
}

#[cfg(all(test, feature = "math"))]
mod tests;
