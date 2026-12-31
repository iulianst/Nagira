//! The formulas in the fields of the page. A field cannot have a picture in place of some text, but it can have one in
//! place of a mark. So the mark is on one byte of the formula, and all others are hidden.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_markdown::{PieceKind, Signs};
use nagira_render::{Field, Math, Role, Style, Unit, UnitKind, image_text};
use rune::{El, InlineImage, Mark, MarkRange, TextEdit};

use super::cells::CellPlace;
use super::draw::{Part, Target};
use super::origin::Origin;
use super::{Active, Page, Where};
use crate::math::{Around, Drawn, Formulas, Key, Shown};
use crate::style::{body_font, font, table_head_font};
use crate::view::formulas::{EM, Inks, MOST_IN_TEXT, mark, one_line};
use crate::view::pictures::Pictures;

/// How a formula of a field is shown.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Showing {
    /// Its TeX, without signs.
    #[default]
    Tex,
    /// The same, with a mark, since it cannot be drawn.
    Failed,
    Drawn,
}

impl From<&Shown> for Showing {
    fn from(shown: &Shown) -> Self {
        match shown {
            Shown::Drawn(_) => Self::Drawn,
            Shown::Failed => Self::Failed,
            Shown::NoRoom | Shown::Waiting => Self::Tex,
        }
    }
}

/// A formula of a field.
pub(super) struct Formula<'a> {
    pub(super) range: Range<usize>,
    tex: &'a str,
    signs: Signs,
    is_apart: bool,
    is_link: bool,
}

/// The formulas of `field`, in order.
pub(super) fn formulas(field: &Field) -> impl Iterator<Item = Formula<'_>> {
    // Both are in order.
    let mut links = field.spans.iter().filter(|span| span.style == Style::Link);
    let mut link = links.next();
    field.units.iter().filter_map(move |unit| {
        let UnitKind::Math {
            tex,
            signs,
            is_apart,
        } = &unit.kind
        else {
            return None;
        };
        while link.is_some_and(|link| link.range.end <= unit.range.start) {
            link = links.next();
        }
        Some(Formula {
            range: usize_range(unit.range),
            tex,
            signs: *signs,
            is_apart: *is_apart,
            is_link: link.is_some_and(|link| link.range.start <= unit.range.start),
        })
    })
}

impl Formula<'_> {
    fn is_display(&self) -> bool {
        self.signs == Signs::Dollars
    }

    /// What is there for it in this text. Asks for nothing.
    fn there(&self, around: Around, formulas: &Formulas) -> Shown {
        formulas.there(&self.key(around))
    }

    pub(super) fn key(&self, around: Around) -> Key {
        Key::new(self.tex, self.is_display(), around, self.is_link)
    }

    fn math(&self) -> Math {
        Math {
            range: ByteRange::default(),
            tex: self.tex.to_owned(),
            is_display: self.is_display(),
        }
    }

    /// Whether its line begins with it, and whether it ends with it, if it has one of its own in `field`.
    fn breaks(&self, field: &Field) -> [bool; 2] {
        let is_among = |range: Range<usize>| self.is_apart && shows(field, &range);
        [
            is_among(0..self.range.start),
            is_among(self.range.end..field.text.len()),
        ]
    }
}

/// The width and the height of the picture of the formula that is all of `field`, before the zoom, if it is there. It is
/// in the text `around`.
pub(super) fn size_alone(field: &Field, around: Around, there: &Formulas) -> Option<[f32; 2]> {
    let mut all = formulas(field);
    let formula = all.next().filter(Formula::is_display)?;
    let is_all = all.next().is_none()
        && field.spans.is_empty()
        && !shows(field, &(0..formula.range.start))
        && !shows(field, &(formula.range.end..field.text.len()));
    match formula.there(around, there) {
        Shown::Drawn(Drawn { size: own, .. }) if is_all => {
            Some([own.width, own.ascent + own.descent].map(|side| side * around.size * EM))
        }
        _ => None,
    }
}

/// A formula beside a point of a field.
pub(super) struct BesideFormula {
    pub(super) range: Range<usize>,
    /// Whether the point is before it.
    pub(super) is_before: bool,
    /// In points, before the zoom.
    pub(super) width: f32,
}

/// Whether `at` is right before the formula with this `range`, or right behind it. Hidden marks beside a formula belong to
/// its side. One with a line of its own has places inside: they are right beside its picture.
fn side(field: &Field, at: usize, range: &Range<usize>) -> Option<bool> {
    if at <= range.start + 1 {
        (at > range.start || !shows(field, &(at..range.start))).then_some(true)
    } else if at + 1 >= range.end {
        (at < range.end || !shows(field, &(range.end..at))).then_some(false)
    } else {
        None
    }
}

/// Whether anything of `range` of a field is seen. An image or a formula is.
pub(super) fn shows(field: &Field, range: &Range<usize>) -> bool {
    let shared = |other: &ByteRange| {
        let start = (other.start as usize).max(range.start);
        (other.end as usize).min(range.end).saturating_sub(start)
    };
    let mut drawn = field.units.iter().filter(|unit| is_drawn(unit));
    let hidden: usize = field.hidden.iter().map(shared).sum();
    hidden < range.end - range.start || drawn.any(|unit| shared(&unit.range) > 0)
}

/// Whether something else is shown in place of a unit, which is all hidden.
pub(super) fn is_drawn(unit: &Unit) -> bool {
    matches!(unit.kind, UnitKind::Image { .. } | UnitKind::Math { .. })
}

/// What is hidden in a field and shows nothing. An image or a formula shows something else.
pub(super) fn concealed(field: &Field) -> Vec<ByteRange> {
    let drawn = field.units.iter().filter(|unit| is_drawn(unit));
    let mut left = drawn.map(|unit| unit.range).peekable();
    let mut hidden = Vec::new();
    for range in &field.hidden {
        let mut start = range.start;
        while let Some(drawn) = left.next_if(|drawn| drawn.start < range.end) {
            hidden.push(ByteRange::new(start, drawn.start));
            start = drawn.end;
        }
        hidden.push(ByteRange::new(start, range.end));
    }
    hidden.retain(|range| !range.is_empty());
    hidden
}

/// The field as Rune holds it. An image shows as in Read mode, and each formula as `showing` says. One that is not there
/// shows its TeX.
pub(super) fn edit_of(field: &Field, showing: &[Showing]) -> TextEdit {
    let mut edit = TextEdit::new(field.text.as_str());
    show(&mut edit, field, showing);
    edit
}

/// Shows the formulas of `edit`, which has the text of `field`, as `showing` says.
fn show(edit: &mut TextEdit, field: &Field, showing: &[Showing]) {
    let mut hidden: Vec<_> = concealed(field).into_iter().map(usize_range).collect();
    let mut shown: Vec<(Range<usize>, String)> = Vec::new();
    let mut marks = Vec::new();
    for unit in &field.units {
        if let UnitKind::Image { alt } = &unit.kind {
            shown.push((usize_range(unit.range), image_text(alt)));
        }
    }
    for (index, formula) in formulas(field).enumerate() {
        let Range { start, end } = formula.range;
        let [before, after] = formula.breaks(field);
        let line_break = |is_there: bool| if is_there { "\n" } else { "" };
        if showing.get(index) != Some(&Showing::Drawn) {
            let tex = one_line(formula.tex);
            let tex = [line_break(before), &tex, line_break(after)].concat();
            shown.push((start..end, tex));
            continue;
        }
        let mut at = start;
        if before {
            shown.push((at..at + 1, "\n".to_owned()));
            at += 1;
        }
        let end = end - usize::from(after);
        if after {
            shown.push((end..end + 1, "\n".to_owned()));
        }
        marks.push(MarkRange::new(at..at + 1, Mark::Pill(index.to_string())));
        hidden.push(at + 1..end);
    }
    shown.sort_unstable_by_key(|(range, _)| range.start);
    edit.clear_replacements();
    edit.set_concealed(hidden);
    edit.set_replacements(shown);
    edit.set_marks(marks);
}

/// The pictures of the formulas of a field as it is drawn.
pub(super) struct Drawings {
    inks: Inks,
    /// Those that are drawn, by the names of their marks.
    images: Vec<Option<InlineImage>>,
    /// One em of each picture, in points.
    ems: Vec<Option<f32>>,
    /// Those that cannot be drawn.
    failed: Vec<Range<usize>>,
}

impl Drawings {
    /// Asks for the formulas of `field`, a text with these inks. `showing` is how the field with the caret shows them:
    /// that has only what was there when it changed.
    pub(super) fn ask(
        field: &Field,
        showing: Option<&[Showing]>,
        inks: Inks,
        pictures: Pictures<'_>,
    ) -> (Self, Vec<Showing>) {
        let mut drawings = Self {
            inks,
            images: Vec::new(),
            ems: Vec::new(),
            failed: Vec::new(),
        };
        let mut out = Vec::new();
        for (index, formula) in formulas(field).take(MOST_IN_TEXT).enumerate() {
            let math = formula.math();
            let shown = inks.shown(&math, formula.is_link, pictures);
            let as_field = showing.map(|showing| showing.get(index).copied().unwrap_or_default());
            let as_shown = as_field.unwrap_or_else(|| Showing::from(&shown));
            let drawn = match &shown {
                Shown::Drawn(drawn) if as_shown == Showing::Drawn => Some(drawn),
                _ => None,
            };
            let image = drawn.map(|drawn| inks.picture(drawn, &math, pictures));
            drawings.images.push(image);
            drawings
                .ems
                .push(drawn.map(|drawn| inks.em_of(drawn, pictures)));
            if as_shown == Showing::Failed {
                drawings.failed.push(formula.range);
            }
            out.push(as_shown);
        }
        (drawings, out)
    }

    /// One em of the picture `index`, in points, if it is drawn.
    pub(super) fn em_of(&self, index: usize) -> Option<f32> {
        self.ems.get(index).copied().flatten()
    }

    /// `input`, a field, with these.
    pub(super) fn on(self, input: El) -> El {
        let Self {
            inks,
            images,
            failed,
            ..
        } = self;
        let input = failed.into_iter().fold(input, |input, range| {
            input.text_decoration(mark(range, inks.mark()))
        });
        if images.iter().all(Option::is_none) {
            return input;
        }
        input.pill_inline_image(move |id| images.get(id.parse::<usize>().ok()?)?.clone())
    }
}

impl Page {
    /// Puts the drawings that are there into the field with the caret. Returns whether anything changed. It asks for
    /// none.
    pub(crate) fn take_drawings(&mut self, formulas: &Formulas) -> bool {
        let active = &self.active;
        // What was just written is not in the document yet. Marks at the old places would move the caret in it.
        if active.edit.text != active.field.text {
            return false;
        }
        let showing = self.showing(formulas);
        if showing == active.showing {
            return false;
        }
        let has_field = self.active.place.field_piece().is_some();
        let active = &mut self.active;
        let was = active.edit.range();
        show(&mut active.edit, &active.field, &showing);
        active.showing = showing;
        // Rune moves the caret within hidden text, which is no move of the caret.
        if has_field && was == (active.from, active.placed) {
            let around = formula_around(&active.field, active.edit.focus);
            if let Some(range) = around.filter(|_| was.0 == was.1) {
                // Marks behind a formula are one hidden text with it. The caret can only be at the end of that.
                let end = |end: usize, hidden: ByteRange| {
                    let is_next = hidden.start as usize == end;
                    if is_next { hidden.end as usize } else { end }
                };
                let end = concealed(&active.field).into_iter().fold(range.end, end);
                active.edit.set_caret(end);
            }
            (active.from, active.placed) = active.edit.range();
        }
        self.revision += 1;
        true
    }

    /// How each formula of the field with the caret can be shown by now.
    fn showing(&self, there: &Formulas) -> Vec<Showing> {
        let around = self.around_active();
        formulas(&self.active.field)
            .take(MOST_IN_TEXT)
            .map(|formula| Showing::from(&formula.there(around, there)))
            .collect()
    }

    /// The text of the field with the caret.
    pub(super) fn around_active(&self) -> Around {
        self.around(self.active_target())
    }

    /// The text of a field.
    fn around(&self, target: Target) -> Around {
        let piece = self.ids.iter().position(|id| *id == target.id);
        let kind = piece.map(|piece| self.split.pieces[piece].kind);
        let style = match (target.part, kind) {
            (Part::Cell { row: 0, .. }, _) => table_head_font(1.0),
            (Part::Text, Some(PieceKind::Heading(level))) => font(Role::Heading(level), 1.0),
            _ => body_font(1.0),
        };
        Around {
            size: style.size,
            is_quoted: piece.is_some_and(|piece| self.is_quoted(piece)),
        }
    }

    /// Moves a caret that Rune put into a formula on to its end, in the direction it came from. A formula with a line of
    /// its own has places inside.
    pub(super) fn leave_formula(&mut self) {
        let active = &mut self.active;
        let focus = active.edit.focus;
        let Some(range) = formula_around(&active.field, focus) else {
            return;
        };
        let from = if active.is_backward {
            active.from
        } else {
            active.placed
        };
        let to = if focus > from { range.end } else { range.start };
        if active.edit.anchor == focus {
            active.edit.set_caret(to);
        } else {
            active.edit.set_selection(active.edit.anchor, to);
        }
    }

    /// Byte `at` of a field, or the nearer end of the formula that it is inside of. The mouse finds places inside of one with
    /// a line of its own.
    pub(super) fn out_of_formula(&self, text: &str, target: Target, at: usize) -> usize {
        let range = self
            .field_of(text, target)
            .and_then(|(_, field)| formula_around(&field, at));
        match range {
            Some(range) if at - range.start < range.end - at => range.start,
            Some(range) => range.end,
            None => at,
        }
    }

    /// Byte `at` of the field with the caret, or the end of the formula that it is inside of where a step down or up gets
    /// past it.
    pub(super) fn past_formula(&self, at: usize, down: bool) -> usize {
        match formula_around(&self.active.field, at) {
            Some(range) if down => range.end,
            Some(range) => range.start,
            None => at,
        }
    }

    /// The field of `target` as it is now, and where it comes from.
    fn field_of(&self, text: &str, target: Target) -> Option<(Origin, Field)> {
        if target == self.active_target() {
            return Some((self.active.origin, self.active.field.clone()));
        }
        let piece = self.ids.iter().position(|id| *id == target.id)?;
        let place = match target.part {
            Part::Cell { row, column } => Where::Cell(CellPlace { piece, row, column }),
            _ => Where::Piece(piece),
        };
        Some(self.field_at(text, place, self.split.pieces[piece].content.start))
    }

    /// The formulas right beside byte `at` of a field.
    pub(super) fn formulas_at(
        &self,
        text: &str,
        target: Target,
        at: usize,
        there: &Formulas,
    ) -> Vec<BesideFormula> {
        let Some((_, field)) = self.field_of(text, target) else {
            return Vec::new();
        };
        let around = self.around(target);
        let size = around.size;
        let beside = formulas(&field).filter_map(|formula| {
            let is_before = side(&field, at, &formula.range)?;
            let width = match formula.there(around, there) {
                Shown::Drawn(drawn) => drawn.size.width * size * EM,
                _ => {
                    rune::text::measure(
                        &one_line(formula.tex),
                        &[],
                        body_font(size / body_font(1.0).size),
                        None,
                    )
                    .0
                }
            };
            Some(BesideFormula {
                width,
                range: formula.range,
                is_before,
            })
        });
        beside.collect()
    }

    /// Whether byte `at` of a field is right before the formula with this `range`, or right behind it.
    pub(super) fn side_of(
        &self,
        text: &str,
        target: Target,
        at: usize,
        range: &Range<usize>,
    ) -> Option<bool> {
        let (_, field) = self.field_of(text, target)?;
        side(&field, at, range)
    }

    /// Selects the formula right before the caret, or right after it. Returns whether there is one.
    pub(super) fn select_formula(&mut self, text: &str, forward: bool) -> bool {
        let Active { origin, field, .. } = &self.active;
        let Some(caret) = origin.byte(self.caret(), field.text.len()) else {
            return false;
        };
        let beside = |formula: &Formula<'_>| {
            let Range { start, end } = formula.range;
            let gap = if forward { caret..start } else { end..caret };
            gap.start <= gap.end && !shows(field, &gap)
        };
        let Some(range) = formulas(field).find(beside).map(|formula| formula.range) else {
            return false;
        };
        self.active.edit.set_selection(range.start, range.end);
        self.follow_caret(text);
        true
    }
}

/// The formula of `field` that byte `at` is inside of.
pub(super) fn formula_around(field: &Field, at: usize) -> Option<Range<usize>> {
    formulas(field)
        .map(|formula| formula.range)
        .find(|range| range.start < at && at < range.end)
}

fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}
