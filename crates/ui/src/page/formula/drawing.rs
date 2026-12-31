//! The caret in the drawing of an open formula. A field with the TeX lies over the picture. Nothing of it is seen but
//! the caret, for which Rune gets the place of each byte from the page. So the caret, input methods and assistive tools
//! are Rune's.

use std::sync::Arc;

use nagira_i18n::Message;
use nagira_markdown::tex::{BoxId, BoxName, Part, PartId, PartKind, Place, Tex};
use rune::tok::Theme;
use rune::{Color, El, Live, TextGeometryLine, TextHighlight, TextStyle, Tx, el};

use super::super::Page;
use super::line::field;
use super::places::{Caret, caret, hit, lines};
use super::{Line, Open};
use crate::State;
use crate::math::{Formulas, OwnPlaces, Places, Rect, Size};
use crate::style::selection_fill;
use crate::view::formulas::MOST_IN_TEXT;

/// A click that waits for the places.
#[derive(Clone, Copy, Debug)]
enum Click {
    /// At this point of the window, before it is known where the drawing is.
    Window([f32; 2]),
    /// At this point of the drawing, in em from its left and its baseline.
    Drawing([f32; 2]),
}

/// The key of the field over the drawing. While its row is scrolled away, it is not laid out.
pub(in crate::page) const OVER: &str = "formula-over";

/// The key of what the drawing is in, and of the drawing in it.
const ROOM: &str = "formula-room";
const SPOT: &str = "formula-spot";

/// How far the ground of an open formula reaches around it and its carets, in points. It is only drawn: nothing moves.
pub(in crate::page) const GROUND_MARGIN: f32 = 3.0;

/// The key of the drawing in its row at this `scale` of the text. A zoom makes another row while the last one still shows,
/// and Rune takes the marks of one key together.
fn spot_key(scale: f32) -> String {
    format!("{SPOT}-{}", scale.to_bits())
}

/// Where the field is until the place of the drawing is known: out of sight, but there for the keyboard.
const UNSEEN: [f32; 2] = [-10_000.0, 0.0];

/// The caret of an open formula whose drawing never had places.
const FIRST: Caret = Caret {
    x: 0.0,
    top: -0.75,
    height: 1.0,
};

/// The caret in a drawn formula.
#[derive(Clone, Debug)]
pub(in crate::page) struct Drawing {
    read: Tex,
    pub(super) place: Place,
    /// The picture of this TeX, and where its parts are. `None` until it is there. The one before shows until then, and
    /// the caret stays where it was in it.
    found: Option<(Size, Arc<Places>)>,
    last: Caret,
    /// How large the picture is that shows.
    size: Size,
    /// The picture that shows, with room for the carets of all its boxes. So it stays the same when the caret moves. `None`
    /// until there are places.
    ground: Option<Rect>,
    /// A click that waits for the places, in points of the window.
    clicked: Option<Click>,
    /// The built part that the next Backspace or Delete deletes.
    pub(super) chosen: Option<PartId>,
    /// Where the picture is in the window, as `[x, y, width, height]`. From the last frame.
    rect: Option<[f32; 4]>,
    room: [f32; 4],
    /// How far the field is from the corner of what the drawing is in.
    at: Arc<Live<[f32; 2]>>,
}

impl Drawing {
    /// The caret at byte `at` of `tex`. `None` if that is not for the drawing: the reader does not know it, or it has a
    /// grid or chemistry in it, which are changed as TeX for now.
    pub(super) fn new(tex: &str, at: usize) -> Option<Self> {
        let read = Tex::read(tex)?;
        let has_grid = |name| matches!(name, BoxName::Cell { .. });
        if read.boxes().iter().any(|own| has_grid(own.name)) {
            return None;
        }
        let is_chemistry = |start: u32| {
            let own = &tex[start as usize..];
            own.starts_with(r"\ce") || own.starts_with(r"\pu")
        };
        // Other commands begin like these, such as `\centerdot`, but are signs.
        let mut pieces = read.parts().iter();
        if pieces.any(|part| part.kind == PartKind::Whole && is_chemistry(part.range.start)) {
            return None;
        }
        let place = place_at(&read, at, tex.len());
        Some(Self {
            read,
            place,
            found: None,
            last: FIRST,
            size: Size {
                width: 0.0,
                ascent: 1.0,
                descent: 0.25,
            },
            ground: None,
            clicked: None,
            chosen: None,
            rect: None,
            room: [0.0; 4],
            at: Arc::new(Live::new(UNSEEN)),
        })
    }

    /// Goes on with `tex` after an edit.
    fn next(&self, tex: &str, at: usize) -> Option<Self> {
        let next = Self::new(tex, at)?;
        Some(Self {
            last: self.caret(),
            size: self.size,
            ground: self.ground,
            rect: self.rect,
            room: self.room,
            at: self.at.clone(),
            ..next
        })
    }

    pub(super) fn read(&self) -> &Tex {
        &self.read
    }

    /// The places, once they are there.
    pub(super) fn places(&self) -> Option<&Places> {
        self.found.as_ref().map(|(_, places)| &**places)
    }

    pub(super) fn caret(&self) -> Caret {
        match self.places() {
            Some(places) => caret(&self.read, places, self.place),
            None => self.last,
        }
    }

    /// Puts the caret to `place`.
    pub(super) fn go(&mut self, place: Place) {
        self.place = place;
        self.chosen = None;
        self.clicked = None;
    }

    /// One em of the drawing, in points. Rune does not say it if only the height changes by less than half a point, as in a
    /// drawing that is made smaller to fit, so it is not kept from then.
    fn em(&self) -> f32 {
        let width = self.rect.map_or(0.0, |[_, _, width, _]| width);
        width / self.size.width.max(f32::EPSILON)
    }

    /// The bytes of the field for Rune, with the text that is being composed.
    fn lines(&self, tex: &str, composed: &str, em: f32) -> Vec<TextGeometryLine> {
        if let Some(places) = self.places() {
            let scale = (em, self.size.ascent);
            return lines(&self.read, places, self.place, tex, composed, scale);
        }
        let Caret { x, top, height } = self.last;
        let count = tex.chars().count() + composed.chars().count();
        vec![TextGeometryLine {
            range: 0..tex.len() + composed.len(),
            rect: [x * em, (top + self.size.ascent) * em, 0.0, height * em],
            carets: vec![x * em; count + 1],
        }]
    }

    /// Puts the caret where the click was, if that waits and the places are there. Returns whether it did.
    fn take_click(&mut self) -> bool {
        let Some((size, places)) = &self.found else {
            return false;
        };
        let at = match (self.clicked, self.rect) {
            (Some(Click::Drawing(at)), _) => at,
            (Some(Click::Window([x, y])), Some([left, top, ..])) if self.em() > 0.0 => {
                [(x - left) / self.em(), (y - top) / self.em() - size.ascent]
            }
            _ => return false,
        };
        self.go(hit(&self.read, places, at));
        true
    }
}

/// A drawing of this `size` and all its boxes. A box is as tall as its caret, which can be taller than what is drawn.
fn ground_of(size: Size, places: &Places) -> Rect {
    let drawn = Rect {
        left: 0.0,
        top: -size.ascent,
        right: size.width,
        bottom: size.descent,
    };
    places.boxes.iter().fold(drawn, |all, own| Rect {
        left: all.left.min(own.left),
        top: all.top.min(own.top),
        right: all.right.max(own.right),
        bottom: all.bottom.max(own.bottom),
    })
}

/// The `places` in the drawing of `source`, for the parts of `read`, which is `tex`: the same TeX, but for blanks. The
/// document has some that the field does not show, such as the line breaks beside the signs, and some wait to be written.
/// `None` if anything else differs.
fn fitted(places: Arc<Places>, source: &str, read: &Tex, tex: &str) -> Option<Arc<Places>> {
    if source == tex {
        return Some(places);
    }
    let drawn = Tex::read(source)?;
    let is_seen = |part: &Part, tex: &str| {
        let own = &tex[part.range.start as usize..part.range.end as usize];
        part.kind != PartKind::Space || !own.starts_with([' ', '\t', '\r', '\n', '%'])
    };
    let mut there = drawn.parts().iter().zip(&places.parts);
    let mut parts = Vec::with_capacity(read.parts().len());
    for part in read.parts() {
        parts.push(if is_seen(part, tex) {
            let (own, rect) = there.find(|(own, _)| is_seen(own, source))?;
            if own.kind != part.kind {
                return None;
            }
            *rect
        } else {
            None
        });
    }
    let is_all = !there.any(|(own, _)| is_seen(own, source));
    (is_all && drawn.boxes().len() == read.boxes().len()).then(|| {
        Arc::new(Places {
            parts,
            boxes: places.boxes.clone(),
        })
    })
}

/// The place that byte `at` stands for. At the end of the TeX that is the outermost one, and else the first.
fn place_at(read: &Tex, at: usize, length: usize) -> Place {
    let outer = |at: usize| Place {
        at: at as u32,
        within: BoxId::ALL,
    };
    if at >= length {
        return outer(length);
    }
    let first = read
        .places()
        .take_while(|place| place.at as usize <= at)
        .last();
    let first = first.map_or(0, |place| place.at);
    let mut own = read.places().filter(|place| place.at == first);
    own.next().unwrap_or(outer(0))
}

/// The name of a box, for assistive tools.
fn name(name: BoxName) -> (Message, Vec<(&'static str, String)>) {
    let message = match name {
        BoxName::All => Message::Formula,
        BoxName::Numerator => Message::BoxNumerator,
        BoxName::Denominator => Message::BoxDenominator,
        BoxName::Power => Message::BoxPower,
        BoxName::Index => Message::BoxIndex,
        BoxName::Root => Message::BoxRoot,
        BoxName::RootIndex => Message::BoxRootIndex,
        BoxName::Above => Message::BoxAbove,
        BoxName::Below => Message::BoxBelow,
        BoxName::Brackets => Message::BoxBrackets,
        BoxName::Text | BoxName::Letters => Message::BoxText,
        BoxName::Group => Message::BoxGroup,
        BoxName::Cell { row, column } => {
            let number = |index: u32| (index + 1).to_string();
            let args = vec![("row", number(row)), ("column", number(column))];
            return (Message::BoxCell, args);
        }
    };
    (message, Vec::new())
}

/// The name of the box with the caret of the open formula.
pub(super) fn box_name(s: &State) -> Option<String> {
    let drawing = s.page.as_ref()?.drawing()?;
    let own = drawing.read.boxes()[drawing.place.within.index()].name;
    let (message, args) = name(own);
    let args: Vec<_> = args
        .iter()
        .map(|(name, arg)| (*name, arg.as_str()))
        .collect();
    Some(s.localizer.text_with(message, &args))
}

impl Open {
    pub(super) fn drawing(&self) -> Option<&Drawing> {
        match &self.line {
            Line::Drawing(drawing) => Some(drawing),
            _ => None,
        }
    }

    pub(super) fn drawing_mut(&mut self) -> Option<&mut Drawing> {
        match &mut self.line {
            Line::Drawing(drawing) => Some(drawing),
            _ => None,
        }
    }

    /// Whether the document has what is seen of the TeX. Blanks at an end can wait, and are not seen in the drawing.
    fn is_written(&self) -> bool {
        self.edit.text.trim() == self.written.trim()
    }

    /// Whether something waits that is seen. An undo of a blank that the drawing does not show would seem to do nothing.
    pub(super) fn shows_waiting(&self) -> bool {
        self.waits() && (self.drawing().is_none() || !self.is_written())
    }

    /// Puts the caret of the drawing back to `place`, if its TeX has that.
    pub(super) fn go_back(&mut self, place: Option<Place>) {
        if let (Some(drawing), Some(place)) = (self.drawing_mut(), place)
            && drawing.read.places().any(|own| own == place)
        {
            drawing.go(place);
        }
    }

    /// The field has other TeX now, or another caret. The TeX decides anew whether the caret can be in the drawing.
    pub(super) fn follow_line(&mut self) {
        let Some(drawing) = self.drawing() else {
            return;
        };
        let (tex, at) = (&self.edit.text, self.edit.focus);
        self.line = match drawing.next(tex, at) {
            _ if self.gone.is_some() || tex.trim().is_empty() => Line::Emptied,
            Some(next) => Line::Drawing(Box::new(next)),
            None => Line::Tex,
        };
    }
}

impl Page {
    /// The caret in the drawing of the open formula, if it is there and not in its TeX.
    pub(super) fn drawing(&self) -> Option<&Drawing> {
        self.open.as_ref()?.drawing()
    }

    pub(super) fn drawing_mut(&mut self) -> Option<&mut Drawing> {
        self.open.as_mut()?.drawing_mut()
    }

    /// Decides once whether an open formula has its caret in the drawing or in the TeX. `can_draw` says whether anything
    /// is drawn.
    pub(in crate::page) fn choose_line(&mut self, can_draw: bool) {
        let Some(open) = &mut self.open else {
            return;
        };
        // Without TeX nothing is drawn where the field could be, nor behind the most formulas that a text shows.
        let has_tex = open.gone.is_none() && !open.edit.text.trim().is_empty();
        let can_draw = can_draw && open.place.index < MOST_IN_TEXT;
        let is_open = matches!(open.line, Line::Undecided | Line::Emptied);
        if can_draw && has_tex && open.is_written() && is_open {
            let drawing = Drawing::new(&open.edit.text, open.edit.focus);
            let clicked = open.clicked.take().map(Click::Window);
            let drawing = drawing.map(|drawing| Drawing { clicked, ..drawing });
            open.line = drawing.map_or(Line::Tex, |drawing| Line::Drawing(Box::new(drawing)));
            self.show_panel();
            self.revision += 1;
        }
    }

    /// Takes the drawing of the open formula once it is there. If it says no places, the TeX is shown.
    pub(in crate::page) fn take_places(&mut self, formulas: &Formulas) {
        let Some(open) = &mut self.open else {
            return;
        };
        let is_written = open.is_written();
        let Line::Drawing(drawing) = &mut open.line else {
            return;
        };
        if drawing.found.is_some() || open.gone.is_some() || !is_written {
            return;
        }
        let there = match formulas.own_places() {
            OwnPlaces::Waiting => return,
            OwnPlaces::There {
                source,
                size,
                places,
            } => {
                let places = fitted(places, &source, &drawing.read, &open.edit.text);
                places.map(|places| (size, places))
            }
            OwnPlaces::Lacking => None,
        };
        if let Some((size, places)) = there {
            drawing.size = size;
            drawing.ground = Some(ground_of(size, &places));
            drawing.found = Some((size, places));
            drawing.take_click();
            self.put_in_place();
        } else {
            open.line = Line::Tex;
            self.show_panel();
        }
        self.revision += 1;
    }

    /// Puts the caret of the field and that of the document where the one of the drawing is.
    pub(super) fn put_in_place(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(at) = open.drawing().map(|drawing| drawing.place.at as usize) else {
            return;
        };
        if open.edit.range() != (at, at) {
            open.edit.set_caret(at);
        }
        self.revision += 1;
    }

    /// Whether this point of the window is where the drawing with the caret was laid out last.
    pub(in crate::page) fn is_on_drawing(&self, [x, y]: [f32; 2]) -> bool {
        let rect = self.drawing().and_then(|drawing| drawing.rect);
        rect.is_some_and(|[left, top, width, height]| {
            left <= x && x <= left + width && top <= y && y <= top + height
        })
    }

    /// Whether this point of the window is on the drawing with the caret, which takes the click then.
    pub(in crate::page) fn click_drawing(&mut self, text: &str, [x, y]: [f32; 2]) -> bool {
        if !self.is_on_drawing([x, y]) {
            return false;
        }
        let Some(drawing) = self.drawing_mut() else {
            return false;
        };
        let Some([left, top, ..]) = drawing.rect else {
            return false;
        };
        // It is on what is seen, also if another drawing is on its way.
        let em = drawing.em().max(f32::EPSILON);
        let [x, y] = [(x - left) / em, (y - top) / em - drawing.size.ascent];
        drawing.clicked = Some(Click::Drawing([x, y]));
        if drawing.take_click() {
            self.put_in_place();
            self.follow_tex(text);
        }
        true
    }

    /// The formula was opened by a click at this point of the window.
    pub(in crate::page) fn is_clicked_at(&mut self, at: [f32; 2]) {
        if let Some(open) = &mut self.open {
            open.clicked = Some(at);
        }
    }
}

#[cfg(all(test, feature = "math"))]
impl Page {
    /// Puts the caret of the open formula into its TeX, as for one that cannot be edited in its drawing.
    pub(crate) fn use_tex(&mut self) {
        if let Some(open) = &mut self.open {
            open.line = Line::Tex;
        }
        self.show_panel();
        self.revision += 1;
    }

    /// Selects in the field of the open formula, as an assistive tool does.
    pub(crate) fn select_as_tool(&mut self, text: &str, anchor: usize, focus: usize) {
        if let Some(open) = &mut self.open {
            open.edit.set_selection(anchor, focus);
        }
        self.follow_tex(text);
    }

    /// Where the caret of the drawing is: its byte and its box.
    pub(crate) fn place_in_drawing(&self) -> Option<(u32, usize)> {
        let place = self.drawing()?.place;
        Some((place.at, place.within.index()))
    }

    /// The caret of the drawing in the window, if the places are there: `[x, y, height]`.
    pub(crate) fn caret_in_drawing(&self) -> Option<[f32; 3]> {
        let drawing = self.drawing()?;
        drawing.places()?;
        let [left, top, ..] = drawing.rect?;
        let em = drawing.em();
        let Caret { x, top: up, height } = drawing.caret();
        Some([
            left + x * em,
            top + (up + drawing.size.ascent) * em,
            height * em,
        ])
    }
}

/// The field over the drawing of the open formula, whose em has this length in points.
pub(crate) fn over(s: &State, em: f32, t: &Theme) -> Option<El> {
    let open = s.page.as_ref()?.open.as_ref()?;
    let drawing = open.drawing()?;
    let composed = open.edit.preedit().map_or("", |(text, _)| text);
    let Size {
        width,
        ascent,
        descent,
    } = drawing.size;
    let field = field(s, open, TextStyle::new(em.max(1.0), 400.0))
        .color(Color::TRANSPARENT)
        .selection_color(Color::TRANSPARENT)
        .caret_color(t.text)
        .text_geometry(drawing.lines(&open.edit.text, composed, em))
        .size((width * em).max(1.0), (ascent + descent) * em);
    let chosen = drawing.chosen.zip(drawing.places());
    let chosen = chosen.and_then(|(part, places)| places.parts[part.index()]);
    let chosen = chosen.map(|rect| {
        el().absolute(rect.left * em, (rect.top + ascent) * em)
            .size((rect.right - rect.left) * em, (rect.bottom - rect.top) * em)
            .fill(selection_fill(t))
    });
    Some(el().key(OVER).children(chosen).child(field))
}

/// The ground of the open formula in the text of a field, once there is one with room for the carets.
pub(in crate::page) fn ground(s: &State, em: f32, t: &Theme) -> Option<El> {
    let drawing = s.page.as_ref()?.drawing()?;
    let rect = drawing.ground?;
    let grown = |length: f32| length * em + 2.0 * GROUND_MARGIN;
    let ground = el()
        .absolute(
            rect.left * em - GROUND_MARGIN,
            (rect.top + drawing.size.ascent) * em - GROUND_MARGIN,
        )
        .size(grown(rect.right - rect.left), grown(rect.bottom - rect.top))
        .fill(selection_fill(t));
    // It can be wider than its place, so it hangs on a point: the corner of the drawing.
    let corner = el().absolute(0.0, 0.0).size(0.0, 0.0);
    Some(corner.live_offset(&*drawing.at).child(ground))
}

/// `field` of the page with its `ground` behind it and the field `over` it. Both are at the drawing that [`spot`] marks,
/// with `em` points for one em. `fit` gives both fields their width.
pub(in crate::page) fn with_over(
    s: &State,
    field: El,
    ground: Option<El>,
    over: Option<El>,
    em: f32,
    fit: impl Fn(El) -> El,
) -> El {
    let field = fit(field);
    let drawing = s.page.as_ref().and_then(Page::drawing);
    let (Some(over), Some(drawing)) = (over, drawing) else {
        return field;
    };
    let scale = s.font_scale();
    let over = over
        .absolute(0.0, 0.0)
        .live_offset(&*drawing.at)
        .on_layout_tx(move |_: &mut State, _, tx| measure(tx, em, scale));
    fit(el())
        .key(ROOM)
        .on_layout_tx(move |_: &mut State, _, tx| measure(tx, em, scale))
        .children(ground)
        .child(field)
        .child(over)
}

/// The field `over` a drawing that is no text and begins at `[left, top]` of its place.
pub(crate) fn over_block(over: El, [left, top]: [f32; 2]) -> El {
    over.absolute(left, top)
        .on_layout_tx(|s: &mut State, rect, tx| {
            let drawing = s.page.as_mut().and_then(Page::drawing_mut);
            // Before the first drawing is there, it has no width.
            if let Some(drawing) = drawing.filter(|drawing| drawing.size.width > 0.0) {
                drawing.rect = Some(rect);
            }
            settle(s, tx);
        })
}

/// Marks the drawing of the open formula in the text of a field. That is its ground, unless [`ground`] draws one with
/// room for the carets.
pub(in crate::page) fn spot(s: &State, highlight: TextHighlight) -> TextHighlight {
    let drawing = s.page.as_ref().and_then(Page::drawing);
    let highlight = if drawing.is_some_and(|drawing| drawing.ground.is_some()) {
        TextHighlight::new(highlight.range(), Color::TRANSPARENT)
    } else {
        highlight.pad(GROUND_MARGIN).vpad(GROUND_MARGIN)
    };
    highlight.key(spot_key(s.font_scale()))
}

/// Asks where the drawing is in the field of the page. Both answers are of the same frame.
fn measure(tx: &mut Tx, em: f32, scale: f32) {
    tx.live_only();
    tx.read_layout(ROOM, |s: &mut State, room, tx| {
        tx.live_only();
        let drawing = s.page.as_mut().and_then(Page::drawing_mut);
        if let (Some(drawing), Some(room)) = (drawing, room) {
            drawing.room = room;
        }
    });
    tx.read_layout(spot_key(scale), move |s: &mut State, spot, tx| {
        let drawing = s.page.as_mut().and_then(Page::drawing_mut);
        if let (Some(drawing), Some(spot)) = (drawing, spot) {
            let [room_left, room_top, ..] = drawing.room;
            // The marked place can begin in the line above and be wider than the drawing. Both end at the same height.
            let [left, top, _, height] = spot;
            let size = drawing.size;
            let own = (size.ascent + size.descent) * em;
            let top = top + height - own;
            drawing.rect = Some([left, top, size.width * em, own]);
            drawing.at.set([left - room_left, top - room_top]);
        }
        settle(s, tx);
    });
}

/// A click that waited can take effect once the place of the drawing is known.
fn settle(s: &mut State, tx: &mut Tx) {
    let drawing = s.page.as_mut().and_then(Page::drawing_mut);
    if drawing.is_some_and(Drawing::take_click) {
        s.on_page(|page, doc| {
            page.put_in_place();
            page.follow_tex(doc.text());
        });
    } else {
        tx.live_only();
    }
}
