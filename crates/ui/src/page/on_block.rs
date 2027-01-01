//! The caret on a block that is drawn in place of its code: a `math` block or a diagram. It has no text on the page, so the whole
//! block has the caret, and a frame shows it.

use std::cell::Cell;
use std::convert::identity;

use nagira_core::{BlockId, ByteRange, newline};
use nagira_i18n::Message;
use nagira_markdown::code_of;
use nagira_markdown::flowchart::{ChartPart, Unread, is_flowchart, read};
use nagira_render::math_row;
use rune::tok::Theme;
use rune::{Align, Color, El, Tx, el, icon, row, text};

use super::diagram::actions::{begin_chart, go_on_from};
use super::diagram::draw::{FieldPlace, Own, around_drawing, part_in, place_of_new, top_of};
use super::diagram::names::{chart_name, part_name};
use super::draw::{Drawn, active_el};
use super::float::owner;
use super::mouse::Under;
use super::selected::Selected;
use super::{Page, Where};
use crate::State;
use crate::diagrams::{LIMITS, Seen, scaled, text_font};
use crate::icons;
use crate::style::body_font;
use crate::view::diagrams::{Placed, in_page, top_in_page};
use crate::view::formulas::alone_el;
use crate::view::items::{CARD_RADIUS, INDENT, code_card, indented};

/// How wide the line of the frame is, in points.
const FRAME_WIDTH: f32 = 2.0;

/// How far the frame is outside the block, in points. It is in the gap between the rows, so it moves nothing.
const FRAME_GAP: f32 = 3.0;

/// How wide the field of an open text is without a place in the drawing, in points.
const WITHOUT_PLACE: f32 = 200.0;

/// The size of the button that makes the first box of a diagram, in points.
const BEGIN_SIZE: f32 = 20.0;

/// The least contrast of the frame to the page.
const FRAME_CONTRAST: f32 = 3.0;

/// The color of the frame: the accent, with as much of the color of the text as it needs to be seen on the page.
fn frame_color(accent: Color, t: &Theme) -> Color {
    let mut mixed = (0..10_u8).map(|part| accent.mix(t.text, f32::from(part) / 10.0));
    let is_seen = |color: &Color| contrast(*color, t.bg) >= FRAME_CONTRAST;
    mixed.find(is_seen).unwrap_or(t.text)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
    a.max(b) / a.min(b)
}

impl Page {
    /// Whether a piece is drawn in place of its code.
    pub(super) fn is_drawn(&self, text: &str, piece: usize) -> bool {
        self.split.pieces[piece].is_drawn(text)
    }

    /// Whether the page shows the drawing of a piece. While its language is typed, it shows the code.
    pub(super) fn shows_drawing(&self, text: &str, piece: usize) -> bool {
        self.active.place != Where::Language(piece) && self.is_drawn(text, piece)
    }

    /// Whether the caret stops at a piece: in its text or on all of it.
    pub(super) fn has_stop(&self, text: &str, piece: usize) -> bool {
        self.is_drawn(text, piece) || self.has_field(text, piece)
    }

    /// Whether the caret is in the language of a piece, and `range` too. While `math` or `mermaid` is typed there, the block shows as
    /// code.
    pub(super) fn is_in_language(&self, text: &str, piece: usize, range: ByteRange) -> bool {
        let is_own =
            matches!(self.active.place, Where::Language(_)) && self.ids[piece] == self.active.id;
        let language = self.split.pieces[piece].language(text);
        is_own && language.is_some_and(|own| own.start <= range.start && range.end <= own.end)
    }

    /// The drawn block with the caret, unless something is selected.
    pub(super) fn own_drawn(&self) -> Option<usize> {
        match self.active.place {
            Where::On(piece) if self.selected.is_none() => Some(piece),
            _ => None,
        }
    }

    /// The diagram with the caret, unless something is selected.
    pub(super) fn own_diagram(&self, text: &str) -> Option<usize> {
        let piece = self.own_drawn()?;
        self.split.pieces[piece].is_diagram(text).then_some(piece)
    }

    /// Where a line of the code of a diagram starts, behind the marks and indents around it. The lines count from 1.
    fn line_of_code(&self, text: &str, piece: usize, line: usize) -> u32 {
        let piece = &self.split.pieces[piece];
        let start = piece.content.start as usize;
        let content = &text[start..piece.content.end as usize];
        let above = newline::lines(content).take(line.saturating_sub(1));
        let above: usize = above.map(|(line, ending)| line.len() + ending.len()).sum();
        let at = start + above.min(content.len());
        (at + piece.line_prefix(text, at)) as u32
    }

    /// The code of each diagram of the page.
    pub(crate) fn diagram_codes(&self, text: &str) -> Vec<String> {
        let pieces = &self.split.pieces;
        let diagrams = (0..pieces.len()).filter(|piece| pieces[*piece].is_diagram(text));
        diagrams.map(|piece| code_of(text, pieces, piece)).collect()
    }

    /// Whether the caret is on a drawn block, in its language or in an item just emptied above it, unless something is
    /// selected.
    pub(super) fn is_at_drawn(&self, text: &str) -> bool {
        let piece = self.active.place.piece();
        self.selected.is_none() && piece.is_some_and(|piece| self.is_drawn(text, piece))
    }

    /// Whether `at` is behind the marker of an item that starts with a drawn block, and before the fence of that.
    pub(super) fn is_above_fence(&self, text: &str, piece: usize, at: u32) -> bool {
        let is_behind = self.bounds(text, piece).is_some_and(|own| own.start < at);
        let language = self.split.pieces[piece].language(text);
        is_behind
            && self.is_drawn(text, piece)
            && language.is_some_and(|language| {
                let fence = text[..language.start as usize].trim_end_matches(['`', '~']);
                at as usize <= fence.len()
            })
    }

    /// Where the drawn block with the caret starts and ends, unless something is selected.
    pub(super) fn own_bounds(&self, text: &str) -> Option<ByteRange> {
        self.own_drawn().and_then(|piece| self.bounds(text, piece))
    }

    /// Whether what is selected, or the block with the caret, has a drawn block in it.
    pub(super) fn takes_drawn(&self, text: &str) -> bool {
        let selected = self.selected.map(Selected::range);
        let Some(range) = selected.or_else(|| self.own_bounds(text)) else {
            return false;
        };
        let holds = |own: ByteRange| range.start <= own.start && own.end <= range.end;
        let mut pieces = self.split.pieces.iter();
        pieces.any(|piece| holds(piece.content) && piece.is_drawn(text))
    }

    /// Whether a drawn block is exactly at `range`.
    pub(super) fn is_drawn_at(&self, text: &str, range: ByteRange) -> bool {
        let pieces = &self.split.pieces;
        let after = pieces.partition_point(|piece| piece.range.start <= range.start);
        let piece = after.checked_sub(1);
        piece.is_some_and(|piece| {
            self.is_drawn(text, piece) && self.bounds(text, piece) == Some(range)
        })
    }

    /// Whether a key that deletes does nothing: it is held down, and has come to a drawn block or has deleted one. Only
    /// a new press deletes the next thing.
    pub(super) fn is_spent(&mut self, is_repeat: bool, deletes: bool) -> bool {
        if !is_repeat {
            self.is_press_spent = false;
        }
        let has_part = self.own_part().is_some() && !self.is_text_open();
        let is_on_drawn = self.own_drawn().is_some() || has_part;
        deletes && is_repeat && (self.is_press_spent || is_on_drawn)
    }
}

/// Shows the code of a diagram in Source Edit, once the text being composed is written: the line that its reason names, or
/// the first one that is not shown.
pub(super) fn show_source(s: &mut State, tx: &mut Tx, id: BlockId) {
    s.when_written(tx, move |s, tx| {
        let place = || {
            let (page, doc) = s.page.as_ref().zip(s.doc.as_ref())?;
            let text = doc.text();
            let piece = page.ids.iter().position(|other| *other == id)?;
            let line = s
                .diagrams
                .line_of(&code_of(text, &page.split.pieces, piece));
            Some(page.line_of_code(text, piece, line))
        };
        if let Some(at) = place() {
            s.show_source_at(at, tx);
        }
    });
}

/// A drawn block without what the caret adds to it.
struct Block {
    drawn: El,
    /// What it is, for a screen reader: its name and its description.
    told: [String; 2],
    /// How far below its top the part with the frame is, if there is one.
    top_of_part: Option<f32>,
    /// Whether the field of the part that is selected is on the drawing.
    has_field: bool,
}

impl Drawn<'_> {
    /// Whether the caret is on this block or on a part of it.
    fn has_caret(&self) -> bool {
        self.page.active.place == Where::On(self.index) || self.own_part().is_some()
    }

    /// The part of this diagram that is selected.
    fn own_part(&self) -> Option<ChartPart> {
        let own = self.page.own_part();
        own.filter(|own| own.piece == self.index)
            .map(|own| own.part)
    }

    /// How far below the top of the row the part with the frame is. Without a drawing, or for a part that is not seen, the
    /// frame is around the diagram. While the drawing is of older code, the part can have no place in it yet.
    fn top_of_part(&self, code: &str, indent: f32) -> Option<f32> {
        let part = self.own_part()?;
        let s = self.pictures.s;
        let seen = s.diagrams.seen(s.diagram_owner(), code)?;
        let picture = &*seen.picture;
        let own = part_in(&seen, part, code).zip(picture.places.as_ref());
        let top = own.and_then(|(part, places)| top_of(places, part));
        let top = top.or(seen.is_old.then_some(0.0))?;
        Some(top_in_page(picture, top, indent, self.pictures))
    }

    fn diagram(&self) -> Block {
        let code = code_of(self.text, &self.page.split.pieces, self.index);
        let indent = self.piece.levels.len() as f32 * INDENT;
        let to_source = |kind, text| self.to_source(kind, text);
        let begin = || self.begin();
        let has_field = Cell::new(false);
        let told = self.told_of_diagram(&code);
        let field = |place: &FieldPlace| {
            has_field.set(true);
            let field = self.field_of_part(place, &told);
            field.absolute(place.left, place.top).w(place.width)
        };
        let plus = |part, size| self.plus(part, size);
        let plus: &dyn Fn(ChartPart, f32) -> El = &plus;
        let shown = self.page.shown_text();
        let own = self.has_caret().then(|| Own {
            part: self.own_part(),
            new: None,
            color: frame_color(self.look.link, &self.look.t),
            text: &shown,
            is_shown: self.page.is_text_shown(),
            field: &field,
            plus: (!self.page.is_text_open()).then_some(plus),
        });
        let owner = self.pictures.s.diagram_owner();
        if own.is_none() {
            self.pictures.s.diagrams.leave_open(owner);
        }
        let around = |seen: &Seen, scale| {
            let own = own.map(|own| {
                let part = own.part.and_then(|part| part_in(seen, part, &code));
                let lacks = own.part.filter(|_| part.is_none());
                Own {
                    part,
                    new: lacks.and_then(|part| place_of_new(seen, part, &code)),
                    ..own
                }
            });
            if own.is_some() {
                self.hold_box(seen, own.and_then(|own| own.part));
            }
            around_drawing(self.id, seen, scale, own)
        };
        let placed = Placed {
            id: self.id,
            indent,
            owner: own.map(|_| owner),
            around: &around,
        };
        let drawn = in_page(
            &code,
            &placed,
            &self.look.t,
            self.pictures,
            begin,
            to_source,
        );
        Block {
            drawn,
            has_field: has_field.get(),
            top_of_part: self.top_of_part(&code, indent),
            told,
        }
    }

    /// The name and the description of the diagram with this code, or of the part of it that is selected.
    fn told_of_diagram(&self, code: &str) -> [String; 2] {
        let s = self.pictures.s;
        let localizer = &*s.localizer;
        let alone = |message| [localizer.text(message), String::new()];
        let description = || {
            if !self.has_caret() {
                String::new()
            } else if s.takes_new_box() {
                localizer.text(Message::EnterEdits)
            } else {
                let note = s.diagram_note();
                note.map_or_else(String::new, |note| note.text(localizer))
            }
        };
        let chart = match read(code, &LIMITS) {
            Ok(chart) if chart.boxes().is_empty() && chart.unknown_lines().is_empty() => {
                return alone(Message::EmptyFlowchart);
            }
            Ok(chart) => chart,
            Err(Unread::Empty) => return alone(Message::EmptyDiagram),
            // It cannot be edited, and what it has is not known.
            Err(_) if is_flowchart(code, &LIMITS) => {
                return [localizer.text(Message::Diagram), description()];
            }
            // Another type. Its parts have no names, so its code is all there is to tell.
            Err(_) => return [localizer.text(Message::Diagram), code.to_owned()],
        };
        let part = self.own_part();
        let part = part.and_then(|part| part_name(code, &chart, part, localizer));
        part.unwrap_or_else(|| [chart_name(&chart, localizer), description()])
    }

    /// Remembers the box that is selected in the drawing, as `drawn`. While the selected one is not in it, the last one stays.
    fn hold_box(&self, seen: &Seen, drawn: Option<ChartPart>) {
        if drawn.is_none() && self.own_part().is_some() {
            return;
        }
        let places = seen.picture.places.as_ref();
        let name = drawn.zip(places).and_then(|(part, places)| match part {
            ChartPart::Box(number) => {
                let own = places.boxes.get(number as usize)?.as_ref()?;
                Some(own.name.clone())
            }
            ChartPart::Arrow(_) => None,
        });
        self.pictures.s.diagrams.hold_box(name);
    }

    /// The field with the text of the part that is selected. Nothing of it is seen until that shows.
    fn field_of_part(&self, place: &FieldPlace, [name, description]: &[String; 2]) -> El {
        let field = active_el(
            self.page,
            self.text,
            place.font,
            self.look,
            self.pictures,
            identity,
        );
        let field = if self.page.is_text_shown() {
            let field = field.color(place.color.unwrap_or(self.look.t.text));
            // The caret is not in a text that is only marked.
            let field = if self.page.is_text_open() {
                field
            } else {
                field.caret_color(Color::TRANSPARENT).caret_blink(false)
            };
            if place.has_ground {
                field.fill(self.look.t.bg)
            } else {
                field
            }
        } else {
            field
                .color(Color::TRANSPARENT)
                .selection_color(Color::TRANSPARENT)
                .caret_color(Color::TRANSPARENT)
                .caret_blink(false)
        };
        field
            .align(Align::Center)
            // What was clicked is in view.
            .reveal_caret_on_focus(false)
            .label(name.as_str())
            .description(description.as_str())
    }

    /// The field of an open text that the drawing has no place for. It is at its upper left.
    fn field_beside(&self, told: &[String; 2], indent: f32) -> El {
        let is_arrow = matches!(self.own_part(), Some(ChartPart::Arrow(_)));
        let font = scaled(text_font(is_arrow), self.look.scale);
        let place = FieldPlace {
            left: indent,
            top: 0.0,
            width: WITHOUT_PLACE * self.look.scale,
            font,
            color: None,
            has_ground: true,
        };
        self.field_of_part(&place, told)
            .absolute(place.left, place.top)
            .w(place.width)
    }

    /// The button `name` that shows the code in Source Edit, at the line to look at.
    fn to_source(&self, kind: &str, name: String) -> El {
        let id = self.id;
        let label = text(name.clone())
            .font(body_font(self.look.scale))
            .color(self.look.link)
            .unselectable()
            .a11y_hidden();
        row()
            .key(format!("{kind}-{id}"))
            .role("button")
            .label(name)
            .child(label)
            .data(Under::Source(id))
            // The mouse is with the layer over the page. This is for a screen reader.
            .on_press(move |s: &mut State, tx: &mut Tx| show_source(s, tx, id))
    }

    /// The button that makes the first box of a diagram.
    fn begin(&self) -> El {
        let id = self.id;
        let size = BEGIN_SIZE * self.look.scale;
        el().key(format!("begin-{id}"))
            .role("button")
            .label(self.pictures.s.localizer.text(Message::AddBox))
            .child(icon(&icons::NEW_BOX, size).color(frame_color(self.look.link, &self.look.t)))
            .data(Under::Begin(id))
            // As for the button to Source Edit.
            .on_press(move |s: &mut State, tx: &mut Tx| begin_chart(s, tx, id))
    }

    /// The plus of this size on a box of a diagram, which makes a new one behind it.
    fn plus(&self, part: ChartPart, size: f32) -> El {
        let id = self.id;
        let color = frame_color(self.look.link, &self.look.t);
        el().key(format!("chart-{id}-plus"))
            .role("button")
            .label(self.pictures.s.localizer.text(Message::AddBox))
            .fill(self.look.t.bg)
            .radius(size / 2.0)
            .child(icon(&icons::NEW_BOX, size).color(color))
            .data(Under::Plus(id, part))
            // As for the button to Source Edit.
            .on_press(move |s: &mut State, tx: &mut Tx| go_on_from(s, tx, id, part))
    }

    fn formula(&self) -> Block {
        let row = math_row(self.text, self.piece);
        let t = &self.look.t;
        let drawn = if let Some(math) = row.math.first() {
            alone_el(&row, math, t, self.pictures, |card| self.with_head(card))
        } else {
            let source = text(row.text.as_str()).w_full().font(self.font()).wrap();
            indented(self.with_head(code_card(t).child(source.inert())), &row)
        };
        Block {
            drawn,
            told: [self.pictures.s.localizer.text(Message::Formula), row.text],
            top_of_part: None,
            has_field: false,
        }
    }

    /// A block that is drawn in place of its code, with a frame if it has the caret.
    pub(super) fn block(&self) -> El {
        let is_diagram = self.piece.is_diagram(self.text);
        let Block {
            drawn,
            told,
            top_of_part,
            has_field,
        } = if is_diagram {
            self.diagram()
        } else {
            self.formula()
        };
        let [name, description] = told.clone();
        // With the caret and without it, the drawing is at the same place in the tree. Else one that is scrolled sideways
        // would jump back to its start.
        let drawn = el().key("drawn").w_full().child(drawn);
        if !self.has_caret() {
            let edge = Some(0.0);
            let target = el()
                .pin(edge, edge, edge, edge)
                .key(self.page.target(self.index).key());
            let place = el().w_full().child(target).child(drawn);
            return place.role("figure").label(name).description(description);
        }
        let indent = self.piece.levels.len() as f32 * INDENT;
        let color = if top_of_part.is_some() {
            Color::TRANSPARENT
        } else {
            frame_color(self.look.link, &self.look.t)
        };
        let edge = Some(-FRAME_GAP);
        let frame = el()
            .pin(Some(indent - FRAME_GAP), edge, edge, edge)
            .border(FRAME_WIDTH, color)
            .radius(CARD_RADIUS);
        if has_field {
            return owner(el().w_full().child(frame).child(drawn));
        }
        if self.page.is_text_open() {
            let field = self.field_beside(&told, indent);
            return owner(el().w_full().child(frame).child(drawn).child(field));
        }
        // It has the keyboard, and nothing of it is seen.
        let look = self.look;
        let field = active_el(
            self.page,
            self.text,
            self.font(),
            look,
            self.pictures,
            identity,
        )
        // It has the text of a box that the drawing lacks.
        .color(Color::TRANSPARENT)
        .selection_color(Color::TRANSPARENT)
        .caret_color(Color::TRANSPARENT)
        .caret_blink(false)
        // What was clicked is in view, though the caret of the field may not be.
        .reveal_caret_on_focus(self.own_part().is_none() && !self.page.part.is_left)
        .label(name)
        .description(description)
        .w_full();
        let field = match top_of_part {
            // Rune scrolls to the field when a key or an input method comes to it, and a diagram can be taller than the page.
            Some(top) => field.absolute(0.0, FRAME_GAP + top),
            None => field,
        };
        // It is below the block, whose tag and button can be clicked then.
        owner(el().w_full().child(frame.child(field)).child(drawn))
    }
}

#[cfg(test)]
mod diagram_tests;
#[cfg(test)]
pub(super) mod tests;
