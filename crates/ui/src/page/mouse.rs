//! The mouse on the page. A layer over the page takes it, because a drag has to go on outside the window
//! and after the block it began in is scrolled away.

use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_markdown::flowchart::ChartPart;
use rune::edit::EditCmd;
use rune::{Cursor, Drag, El, Phase, Pick, Picked, PointerEvent, PointerPress, TextHit, Tx, el};

use super::cells::CellPlace;
use super::diagram::PartPlace;
use super::diagram::actions::{begin_chart, go_on_from};
use super::draw::{PAGE_KEY, Part, Target};
use super::formula::drawing::OVER;
use super::on_block::show_source;
use super::pictures::{BesideFormula, edit_of};
use super::reading::whole_units;
use super::selected::Selected;
use super::tag::open_tag;
use super::{Page, Where, menu};
use crate::State;
use crate::copied::{CodeAt, copy_code};
use crate::document::Document;
use crate::links::{hear_presses, is_rest_of_click, remember_press};

/// How far the pointer goes with the button down before it selects, in points.
const SLOP: f32 = 3.0;

/// The data of a drag that does nothing until the button is up. Otherwise it is 1 once the drag selects, and 0 before.
const IGNORED: f32 = -1.0;

/// How far the page scrolls in a frame while the pointer is outside it, as a part of how far it is outside.
const SCROLL_PART: f32 = 0.2;

/// The most that the page scrolls in a frame, in points.
const SCROLL_MAX: f32 = 60.0;

/// What is under the pointer where no text is. The elements of the page say it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Under {
    /// The box of a task.
    Box(BlockId),
    /// A block without text of its own: a table, a rule or a drawing.
    Block(BlockId),
    /// The drawing of a diagram. What of it is there is looked for at once, so nothing else sees this.
    Drawing(BlockId),
    /// A box or an arrow of a diagram.
    Part(BlockId, ChartPart),
    /// The plus on this box of a diagram, which is selected. It makes a new box behind that. All but a click takes it for the
    /// box, so nothing else sees this.
    Plus(BlockId, ChartPart),
    /// The last drawing of a diagram whose code is not drawn, or not yet. A press there does nothing.
    Last,
    /// The tag with the language of code.
    Tag(BlockId),
    /// The button that copies code.
    Copy(BlockId),
    /// The button that shows this line of the code of a diagram in Source Edit.
    Source(BlockId),
    /// The button that makes the first box of a diagram.
    Begin(BlockId),
    /// The rest of the line at the top of code.
    Head(BlockId),
    /// The space below the last block.
    End,
}

/// What the mouse does on the page.
#[derive(Clone, Debug, Default)]
pub(super) struct Mouse {
    under: Option<Under>,
    /// The box whose plus is there. `under` has the box itself then.
    plus: Option<(BlockId, ChartPart)>,
    press: Option<Press>,
    is_down: bool,
    /// Whether the first of the clicks that follow each other opened a tag. The others leave its name selected.
    has_opened_tag: bool,
    /// The nearest place in the open text to the point asked about last, and whether that is on its field.
    in_text: Option<(usize, bool)>,
    /// What of the open text was pressed. A drag selects from there.
    text_anchor: Option<(usize, usize)>,
    /// Whether text was composed since the last press.
    has_composed: bool,
    pub(super) cursor: Cursor,
    /// Where the mouse is over the page, in points of the window.
    at: Option<[f32; 2]>,
    /// The block whose copy button is under the mouse.
    pub(super) icon: Option<BlockId>,
}

/// The last press of the button.
#[derive(Clone, Copy, Debug)]
struct Press {
    /// What stays selected during a drag: a place, a word or a block.
    anchor: ByteRange,
    /// What was pressed.
    found: ByteRange,
    grain: Grain,
    /// Whether it selects, as a drag does, and a press with Shift or of a word.
    selects: bool,
    /// Where the caret goes, unless something is selected.
    aim: Aim,
    /// Whether it is on the part of a diagram that was selected already. A click there opens its text.
    is_on_own_part: bool,
}

/// What a drag selects by.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Grain {
    Letter,
    Word,
    Block,
}

/// Where a click puts the caret.
#[derive(Clone, Copy, Debug)]
enum Aim {
    At(u32),
    /// In a cell, which can share its place with others that its row lacks.
    In(Target, u32),
    /// On a part of a diagram, which is selected then.
    Part(BlockId, ChartPart),
    End,
    /// It stays, in a row that is not in the document.
    Stay,
}

impl Mouse {
    /// Text is being composed in the field with the caret.
    pub(super) fn follow_composition(&mut self) {
        self.has_composed = true;
    }

    /// Follows an edit of the document. Another block can have the id of the one under the mouse then.
    pub(super) fn follow(&mut self, made: &Replacement) {
        self.icon = None;
        // The places in the text can be others now.
        self.text_anchor = None;
        let Some(press) = &mut self.press else {
            return;
        };
        for range in [&mut press.anchor, &mut press.found] {
            let (start, end) = (made.moved(range.start), made.moved(range.end));
            *range = ByteRange::new(start, end.max(start));
        }
        match &mut press.aim {
            Aim::At(at) | Aim::In(_, at) => *at = made.moved(*at),
            // The diagram can have other parts now, and the edit can have selected one.
            Aim::Part(..) => {
                press.aim = Aim::Stay;
                press.is_on_own_part = false;
            }
            Aim::End | Aim::Stay => {}
        }
    }
}

/// The layer over the page.
pub(crate) fn layer(page: &Page) -> El {
    let edge = Some(0.0);
    hear_presses(el())
        .key("page-mouse")
        .pin(edge, edge, edge, edge)
        .cursor(page.mouse.cursor)
        .wheel_passes_below()
        .preserve_focus_on_press(true)
        .on_drag(drag)
        .on_secondary_press(open_menu)
        .on_pointer_move_local(hover)
        .on_hover_change(|s: &mut State, is_inside: bool, tx: &mut Tx| {
            let mouse = s.page.as_mut().map(|page| &mut page.mouse);
            let icon = mouse.filter(|_| !is_inside).and_then(|mouse| {
                mouse.at = None;
                mouse.icon.take()
            });
            if icon.is_none() {
                tx.live_only();
            }
        })
}

/// Remembers where the mouse is, as a scroll can bring something else there.
fn hover(s: &mut State, at: PointerEvent, tx: &mut Tx) {
    let at = [at.window_x, at.window_y];
    if let Some(page) = &mut s.page {
        page.mouse.at = Some(at);
    }
    // A move alone changes nothing that is drawn.
    tx.live_only();
    show_under(tx, at);
}

/// The page scrolled, so something else can be under a mouse that did not move.
pub(crate) fn follow_scroll(s: &State, tx: &mut Tx) {
    let mouse = s.page.as_ref().map(|page| &page.mouse);
    if let Some(at) = mouse.filter(|mouse| !mouse.is_down).and_then(|it| it.at) {
        show_under(tx, at);
    }
}

/// The pointer is a hand over what can be pressed: the box of a task, the tag and the button of code, and the
/// buttons of a diagram.
fn show_under(tx: &mut Tx, [x, y]: [f32; 2]) {
    tx.element_at_in_with(PAGE_KEY, x, y, Pick::new(), |s: &mut State, hit, tx| {
        let (cursor, icon) = match under(hit.as_ref()) {
            Some(Under::Copy(id)) => (Cursor::Pointer, Some(id)),
            Some(
                Under::Box(_)
                | Under::Tag(_)
                | Under::Source(_)
                | Under::Begin(_)
                | Under::Plus(..),
            ) => (Cursor::Pointer, None),
            _ => (Cursor::Text, None),
        };
        let mouse = s.page.as_mut().map(|page| &mut page.mouse);
        match mouse.filter(|mouse| (mouse.cursor, mouse.icon) != (cursor, icon)) {
            Some(mouse) => (mouse.cursor, mouse.icon) = (cursor, icon),
            None => tx.live_only(),
        }
    });
}

fn under(hit: Option<&Picked>) -> Option<Under> {
    hit?.data::<Under>().copied()
}

/// Asks what is at a point. The answer for the text comes after the one for what is not text, in the same
/// frame. One asked for in an answer would come a frame later, after the next move.
fn find(
    tx: &mut Tx,
    [x, y]: [f32; 2],
    then: impl FnOnce(&mut State, Option<TextHit>, &mut Tx) + Send + 'static,
) {
    tx.element_at_in_with(PAGE_KEY, x, y, Pick::new(), |s: &mut State, hit, _| {
        let (under, plus) = match (under(hit.as_ref()), &hit) {
            (Some(Under::Drawing(id)), Some(hit)) => (Some(s.under_drawing(id, hit)), None),
            (Some(Under::Plus(id, part)), _) => (Some(Under::Part(id, part)), Some((id, part))),
            (under, _) => (under, None),
        };
        if let Some(page) = &mut s.page {
            page.mouse.under = under;
            page.mouse.plus = plus;
        }
    });
    tx.text_at_in(PAGE_KEY, x, y, true, then);
}

/// Asks what was pressed. Above or below the text, the answer would be its start or its end. A press goes to
/// the nearest letter.
fn find_pressed(
    tx: &mut Tx,
    [x, y]: [f32; 2],
    then: impl FnOnce(&mut State, Option<TextHit>, &mut Tx) + Send + 'static,
) {
    find(tx, [x, y], move |s, hit, tx| {
        let under = s.page.as_ref().and_then(|page| page.mouse.under);
        let line = hit.as_ref().map(TextHit::rect);
        let is_beside = |[_, top, _, height]: &[f32; 4]| *top <= y && y <= top + height;
        match (under, line) {
            (None, Some(line)) if !is_beside(&line) => {
                let [_, top, _, height] = line;
                let y = y.clamp(top + 1.0, (top + height - 1.0).max(top + 1.0));
                tx.text_at_in(PAGE_KEY, x, y, true, then);
            }
            _ => then(s, hit, tx),
        }
    });
}

fn drag(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    let is_down = drag.phase == Phase::Down;
    if is_down {
        // The rest of a double click on a link that opened this document. It is asked now, since a press that is held
        // longer would not look like one any more.
        drag.data = if is_rest_of_click(s, tx) {
            IGNORED
        } else {
            0.0
        };
    }
    if drag.data < 0.0 {
        return;
    }
    if is_down {
        start_drag(s, drag, tx);
        return;
    }
    let point = drag.window_point();
    let is_over = drag.phase == Phase::Up;
    if drag.dx.abs().max(drag.dy.abs()) > SLOP {
        drag.data = 1.0;
    }
    if drag.data > 0.0 {
        let point = keep_inside(drag, is_over, tx);
        find_in_text(s, tx, point);
        find(tx, point, |s, hit, _| extend(s, hit.as_ref()));
    }
    if is_over {
        // Also a question, so that it is answered after the ones before it.
        let opens = drag.data == 0.0 && !drag.press_mods().shift;
        let is_click = opens && drag.clicks < 2;
        find(tx, point, move |s, hit, tx| {
            release(s, tx);
            if opens && s.page.as_ref().is_some_and(Page::is_press_on_own_part) {
                s.open_text_at(point, tx);
                return;
            }
            // The press was in the open formula.
            let is_open = s.page.as_ref().is_some_and(Page::is_formula_open);
            let open_block = |page: &mut Page, doc: &mut Document| {
                let is_block = page.open_block(doc.text());
                page.is_clicked_at(point);
                is_block
            };
            if !is_click || is_open || s.on_page(open_block) == Some(true) {
                return;
            }
            if let Some(hit) = hit {
                find_formula(s, &hit, point, tx);
            }
        });
    }
}

/// Opens the formula that a click at this point is on. Rune gives the same place for the letter beside it. So this also
/// asks for the places half a picture to the left and to the right: from within the picture, one of them is on its other
/// side.
fn find_formula(s: &State, hit: &TextHit, point: [f32; 2], tx: &mut Tx) {
    let [x, y] = point;
    let (Some(page), Some(doc)) = (&s.page, &s.doc) else {
        return;
    };
    let [_, top, room, height] = hit.rect();
    if page.mouse.under.is_some() || y < top || top + height < y {
        return;
    }
    let Some(target) = hit.key().and_then(Target::of_key) else {
        return;
    };
    let caret = page.caret();
    let beside = page.formulas_at(doc.text(), target, hit.offset(), &s.formulas);
    for BesideFormula {
        range,
        is_before,
        width,
    } in beside
    {
        let half = (width * s.font_scale()).min(room) / 2.0;
        for x in [x - half, x + half] {
            let range = range.clone();
            tx.text_at_in(PAGE_KEY, x, y, true, move |s: &mut State, hit, _| {
                let Some(hit) =
                    hit.filter(|hit| hit.key().and_then(Target::of_key) == Some(target))
                else {
                    return;
                };
                s.on_page(|page, doc| {
                    let is_other =
                        page.side_of(doc.text(), target, hit.offset(), &range) == Some(!is_before);
                    // Something else can have happened since.
                    if is_other && page.caret() == caret && !page.mouse.is_down {
                        page.open_clicked(doc.text(), target, &range);
                        page.is_clicked_at(point);
                    }
                });
            });
        }
    }
}

fn start_drag(s: &mut State, drag: &Drag, tx: &mut Tx) {
    let point = drag.window_point();
    let grain = match drag.clicks {
        0 | 1 => Grain::Letter,
        2 => Grain::Word,
        _ => Grain::Block,
    };
    let has_shift = drag.press_mods().shift;
    if let Some(page) = &mut s.page {
        page.mouse.press = None;
        page.mouse.text_anchor = None;
        page.mouse.is_down = true;
        // A key can have closed it since then.
        page.mouse.has_opened_tag &= drag.clicks > 1 && page.tag.is_some();
        if page.mouse.has_opened_tag || drag.clicks > 1 && page.is_formula_open() {
            return;
        }
    }
    find_in_text(s, tx, point);
    // A click in the drawing with the caret moves that.
    on_drawing(
        s,
        tx,
        point,
        |_, _| {},
        move |tx| {
            press_page(tx, point, grain, has_shift);
        },
    );
}

/// Does `inside` with a click on the drawing with the caret, which has moved that, and `beside` with any other.
fn on_drawing(
    s: &State,
    tx: &mut Tx,
    point: [f32; 2],
    inside: impl FnOnce(&mut State, &mut Tx) + 'static,
    beside: impl FnOnce(&mut Tx) + 'static,
) {
    if !s
        .page
        .as_ref()
        .is_some_and(|page| page.is_on_drawing(point))
    {
        beside(tx);
        return;
    }
    // Its row can be scrolled away since then.
    tx.read_layout(OVER, move |s: &mut State, rect, tx| {
        let is_there = rect.is_some();
        let is_taken = s.on_page(|page, doc| is_there && page.click_drawing(doc.text(), point));
        if is_taken == Some(true) {
            inside(s, tx);
        } else {
            beside(tx);
        }
    });
}

/// Asks where a point is in the open text of a part. The answer comes before those to what is asked next.
fn find_in_text(s: &mut State, tx: &mut Tx, [x, y]: [f32; 2]) {
    let Some(page) = &mut s.page else {
        return;
    };
    page.mouse.in_text = None;
    if !page.is_text_open() {
        return;
    }
    let key = page.active_key();
    tx.text_offset_at(key.clone(), x, y, |s: &mut State, at, _| {
        if let Some(page) = &mut s.page {
            page.mouse.in_text = at.map(|at| (at, false));
        }
    });
    // That is the nearest letter, also for a point beside the field.
    tx.read_layout(key, move |s: &mut State, rect, _| {
        let is_in = |[left, top, width, height]: [f32; 4]| {
            left <= x && x < left + width && top <= y && y < top + height
        };
        if let Some((_, is_on_field)) = s.page.as_mut().and_then(|page| page.mouse.in_text.as_mut())
        {
            *is_on_field = rect.is_some_and(is_in);
        }
    });
}

fn press_page(tx: &mut Tx, point: [f32; 2], grain: Grain, has_shift: bool) {
    find_pressed(tx, point, move |s, hit, tx| {
        let mouse = s.page.as_mut().map(|page| &mut page.mouse);
        if mouse.is_some_and(|mouse| std::mem::take(&mut mouse.has_composed)) {
            // The press wrote the composed text, which is not drawn yet. The answer to a question asked
            // now comes after the next frame.
            find_in_text(s, tx, point);
            find_pressed(tx, point, move |s, hit, tx| {
                press(s, hit.as_ref(), grain, has_shift, tx);
            });
        } else {
            press(s, hit.as_ref(), grain, has_shift, tx);
        }
    });
}

/// The nearest point on the page. The page scrolls while the pointer is above or below it.
fn keep_inside(drag: &Drag, is_over: bool, tx: &mut Tx) -> [f32; 2] {
    let [x, y] = drag.window_point();
    let top = y - drag.y;
    let bottom = top + drag.h;
    let outside = (y - bottom).max(0.0) + (y - top).min(0.0);
    if outside != 0.0 && !is_over {
        let step = (outside * SCROLL_PART).clamp(-SCROLL_MAX, SCROLL_MAX);
        tx.scroll_by_f64("doc", None, Some(f64::from(step)));
        tx.drag_repeat_next_frame();
    }
    [x, y.clamp(top + 1.0, (bottom - 1.0).max(top + 1.0))]
}

/// The button went down.
fn press(s: &mut State, hit: Option<&TextHit>, grain: Grain, has_shift: bool, tx: &mut Tx) {
    if s.on_page(|page, doc| page.press_in_text(doc, grain, has_shift)) == Some(true) {
        return;
    }
    let mouse = s.page.as_ref().map(|page| &page.mouse);
    // The second press of a double click is for the box: the first one brought the plus.
    if let Some((id, part)) = mouse.and_then(|mouse| mouse.plus)
        && grain == Grain::Letter
        && !has_shift
    {
        remember_press(s);
        return go_on_from(s, tx, id, part);
    }
    match mouse.and_then(|mouse| mouse.under) {
        Some(Under::Box(id)) => return press_box(s, tx, id),
        Some(Under::Tag(id)) => {
            if let Some(page) = &mut s.page {
                page.mouse.has_opened_tag = true;
            }
            return open_tag(s, tx, id);
        }
        Some(Under::Copy(id)) => return copy_code(s, tx, CodeAt::Block(id)),
        Some(Under::Source(id)) => {
            remember_press(s);
            return show_source(s, tx, id);
        }
        Some(Under::Begin(id)) => {
            remember_press(s);
            return begin_chart(s, tx, id);
        }
        _ => {}
    }
    s.on_page(|page, doc| page.start_press(doc.text(), hit, grain, has_shift));
    // Text that is written first moves the place, which the press follows.
    s.when_written(tx, |s, _| {
        s.on_page(|page, doc| page.show_press(doc.text()));
    });
}

/// The right button was released. A press beside the selection puts the caret where it is, as a click does.
fn open_menu(s: &mut State, at: PointerPress, tx: &mut Tx) {
    let point = [at.x, at.y];
    find_in_text(s, tx, point);
    // In the drawing with the caret it moves that, and the formula stays open.
    on_drawing(
        s,
        tx,
        point,
        move |s, tx| menu::open(s, at, tx),
        move |tx| open_page_menu(at, tx),
    );
}

fn open_page_menu(at: PointerPress, tx: &mut Tx) {
    find_pressed(tx, [at.x, at.y], move |s, hit, tx| {
        // The places in composed text are others once it is written.
        if !s.is_composing() && s.on_page(Page::point_in_text) == Some(true) {
            menu::open(s, at, tx);
            return;
        }
        s.on_page(|page, doc| {
            page.mouse.press = None;
            page.start_press(doc.text(), hit.as_ref(), Grain::Letter, false);
        });
        // Text that is written first moves the place, which the press follows.
        s.when_written(tx, move |s, tx| {
            s.on_page(|page, doc| {
                if !page.is_press_selected() {
                    page.release(doc.text());
                }
                page.take_focus();
            });
            menu::open(s, at, tx);
        });
    });
}

/// Checks the box of a task, or clears it. The caret stays.
fn press_box(s: &mut State, tx: &mut Tx, id: BlockId) {
    s.when_written(tx, move |s, _| {
        s.on_page(|page, doc| {
            page.toggle_box(doc, id);
            page.take_focus();
        });
    });
}

fn extend(s: &mut State, hit: Option<&TextHit>) {
    if s.is_composing() {
        return;
    }
    s.on_page(|page, doc| {
        if !page.extend_in_text() {
            page.extend(doc.text(), hit);
        }
    });
}

fn release(s: &mut State, tx: &mut Tx) {
    s.when_written(tx, |s, _| {
        s.on_page(|page, doc| page.release(doc.text()));
    });
}

impl Page {
    /// The place in the open text that was pressed, on its field or beside that on its part.
    fn pressed_in_text(&mut self) -> Option<(usize, PartPlace)> {
        let (at, is_on_field) = self.mouse.in_text.take()?;
        let own = self.own_part().filter(|_| self.is_text_open())?;
        (is_on_field || self.is_over_own_part()).then_some((at, own))
    }

    /// Puts the caret where the right button pressed the open text, unless that is selected. Returns whether it was pressed.
    fn point_in_text(&mut self, doc: &mut Document) -> bool {
        let Some((at, _)) = self.pressed_in_text() else {
            return false;
        };
        let (from, to) = self.active.edit.range();
        if from == to || at < from || to < at {
            doc.end_run();
            self.active.select(at, at);
        }
        self.mouse.press = None;
        self.take_focus();
        true
    }

    /// Puts the caret where the open text of a part was pressed, or selects there. Returns whether it was pressed.
    fn press_in_text(&mut self, doc: &mut Document, grain: Grain, has_shift: bool) -> bool {
        let Some((at, own)) = self.pressed_in_text() else {
            return false;
        };
        // The field can be larger than its part in the drawing, so what is under it does not count. The text is open, and the
        // release has nothing to do.
        let bounds = self.bounds(doc.text(), own.piece);
        self.mouse.press = bounds.map(|found| Press {
            anchor: found,
            found,
            grain: Grain::Letter,
            selects: false,
            aim: Aim::Part(self.ids[own.piece], own.part),
            is_on_own_part: false,
        });
        doc.end_run();
        let anchor = self.active.edit.anchor;
        let (from, to) = match grain {
            Grain::Letter if has_shift => (anchor, at),
            Grain::Letter => (at, at),
            Grain::Word => {
                let edit = &mut self.active.edit;
                edit.set_caret(at);
                edit.apply_command(EditCmd::SelectWord, None, true, None, 0);
                edit.range()
            }
            Grain::Block => (0, self.active.field.text.len()),
        };
        self.active.select(from, to);
        self.mouse.text_anchor = Some(if has_shift { (from, from) } else { (from, to) });
        self.take_focus();
        true
    }

    /// Selects in the open text to the pointer, for a drag that began there. Returns whether it did. Past the diagram, the
    /// drag takes that whole.
    fn extend_in_text(&mut self) -> bool {
        let own = self.own_part().filter(|_| self.is_text_open());
        let Some(((from, to), own)) = self.mouse.text_anchor.zip(own) else {
            return false;
        };
        let Some((at, is_on_field)) = self.mouse.in_text.take() else {
            return true;
        };
        let is_on_diagram = match self.mouse.under {
            Some(Under::Block(id) | Under::Drawing(id) | Under::Part(id, _)) => {
                id == self.ids[own.piece]
            }
            Some(Under::Last) => true,
            _ => false,
        };
        if !is_on_field && !is_on_diagram {
            self.mouse.text_anchor = None;
            return false;
        }
        if at < from {
            self.active.select(to, at);
        } else {
            self.active.select(from, at.max(to));
        }
        true
    }

    /// Opens the `math` block that was clicked. Returns whether it was one.
    fn open_block(&mut self, text: &str) -> bool {
        let is_block = matches!(self.mouse.under, Some(Under::Block(_)));
        is_block && self.own_drawn().is_some() && self.open_selected(text)
    }

    fn start_press(&mut self, text: &str, hit: Option<&TextHit>, grain: Grain, has_shift: bool) {
        let Some((found, aim)) = self.found(text, hit, grain) else {
            return;
        };
        let is_on_own_part = self.is_over_own_part();
        // Several clicks on a part select it, and never the block.
        let grain = if matches!(aim, Aim::Part(..)) {
            Grain::Letter
        } else {
            grain
        };
        let start = self.ends().anchor;
        let is_click = grain == Grain::Letter && !has_shift;
        self.mouse.press = Some(Press {
            anchor: if has_shift {
                ByteRange::new(start, start)
            } else {
                found
            },
            found,
            grain,
            selects: !is_click,
            aim,
            is_on_own_part,
        });
    }

    fn is_press_on_own_part(&self) -> bool {
        self.mouse.press.is_some_and(|press| press.is_on_own_part)
    }

    /// Whether the part of a diagram that is selected is at the point asked about last.
    fn is_over_own_part(&self) -> bool {
        self.own_part().is_some_and(|own| {
            matches!(self.mouse.under, Some(Under::Part(id, part)) if self.ids[own.piece] == id && own.part == part)
        })
    }

    /// Whether the diagram whose part is selected is at the point asked about last.
    fn is_over_own_diagram(&self) -> bool {
        self.own_part().is_some_and(|own| {
            matches!(self.mouse.under, Some(Under::Part(id, _) | Under::Block(id)) if self.ids[own.piece] == id)
        })
    }

    /// Whether the diagram whose part is selected was pressed. An edit since then can have moved its end, but not its start.
    fn is_press_on_own_diagram(&self, text: &str) -> bool {
        let own = self.own_part().and_then(|own| self.bounds(text, own.piece));
        let press = self.mouse.press;
        own.zip(press)
            .is_some_and(|(own, press)| own.start == press.found.start)
    }

    /// Whether all of what was pressed is selected.
    fn is_press_selected(&self) -> bool {
        let range = self.ends().range();
        let holds = |press: Press| range.start <= press.found.start && press.found.end <= range.end;
        !range.is_empty() && self.mouse.press.is_some_and(holds)
    }

    /// Shows what was pressed. The caret waits for the release if a row opens or closes with it.
    fn show_press(&mut self, text: &str) {
        self.drop_formula();
        self.leave_closed(text);
        self.take_focus();
        let Some(press) = self.mouse.press else {
            return;
        };
        if !self.mouse.is_down {
            self.release(text);
        } else if !press.selects {
            let is_text = |place| {
                matches!(
                    place,
                    Where::Piece(_) | Where::Cell(_) | Where::On(_) | Where::Part(_)
                )
            };
            match press.aim {
                _ if !is_text(self.active.place) => {}
                Aim::In(target, at) => self.go_to_target(text, target, at),
                Aim::Part(id, part) => self.select_part(text, id, part),
                Aim::At(at) if is_text(self.place_of(text, at)) => self.set_caret(text, at),
                _ => {}
            }
        } else {
            self.extend_to(text, press.found);
        }
    }

    /// Selects to what is under the pointer.
    fn extend(&mut self, text: &str, hit: Option<&TextHit>) {
        // The text of a box stays open until the drag leaves its diagram. A press below the last block leaves it open too, and
        // a drag from there selects.
        if self.is_text_open() && self.is_press_on_own_diagram(text) && self.is_over_own_diagram() {
            return;
        }
        let grain = self.mouse.press.map(|press| press.grain);
        let found = grain.and_then(|grain| self.found(text, hit, grain));
        if let Some((found, _)) = found {
            self.extend_to(text, found);
        }
    }

    fn extend_to(&mut self, text: &str, found: ByteRange) {
        let Some(press) = &mut self.mouse.press else {
            return;
        };
        press.selects = true;
        let ByteRange { start, end } = press.anchor;
        let selected = if found.start < start {
            Selected {
                anchor: end,
                caret: found.start,
            }
        } else {
            Selected {
                anchor: start,
                caret: found.end.max(end),
            }
        };
        self.select_whole(text, selected);
    }

    fn release(&mut self, text: &str) {
        self.mouse.is_down = false;
        let Some(press) = self.mouse.press else {
            return;
        };
        // A drag that came back, or that went nowhere, is a click. So is one within a drawn block, or the next letter would
        // take its place. That can start in its code, which shows while the caret is in its language.
        let (range, found) = (self.ends().range(), press.found);
        let is_inside = range.start < found.start && found.end < range.end;
        let is_on_block = (range == found || is_inside) && self.is_drawn_at(text, range);
        let has_selection = press.selects && !range.is_empty() && !is_on_block;
        match press.aim {
            _ if has_selection => self.settle(text),
            Aim::At(at) => self.set_caret(text, at),
            Aim::In(target, at) => self.go_to_target(text, target, at),
            Aim::Part(id, part) => self.select_part(text, id, part),
            Aim::End => self.set_caret_at_end(text),
            // The drag selected the diagram whose part was pressed, and an edit since then took the part.
            Aim::Stay if is_on_block => self.set_caret(text, range.start),
            Aim::Stay => {}
        }
        self.take_focus();
    }

    /// What is at the point asked about last, and where a click there puts the caret.
    fn found(&self, text: &str, hit: Option<&TextHit>, grain: Grain) -> Option<(ByteRange, Aim)> {
        match self.mouse.under {
            Some(
                own @ (Under::Block(id)
                | Under::Source(id)
                | Under::Begin(id)
                | Under::Drawing(id)
                | Under::Part(id, _)
                | Under::Plus(id, _)),
            ) => {
                let piece = self.ids.iter().position(|other| *other == id)?;
                let block = self.bounds(text, piece)?;
                let aim = match own {
                    Under::Part(id, part) | Under::Plus(id, part) => Aim::Part(id, part),
                    _ => Aim::At(self.split.pieces[piece].content.start),
                };
                return Some((block, aim));
            }
            Some(Under::Tag(id) | Under::Copy(id) | Under::Head(id)) => {
                let piece = self.ids.iter().position(|other| *other == id)?;
                let at = self.code_start(text, piece);
                return Some((ByteRange::new(at, at), Aim::At(at)));
            }
            Some(Under::End) => {
                let last = self.split.pieces.len().checked_sub(1);
                let bounds = last.and_then(|last| self.bounds(text, last));
                let end = bounds.map_or(self.caret(), |bounds| bounds.end);
                return Some((ByteRange::new(end, end), Aim::End));
            }
            Some(Under::Last) => return None,
            Some(Under::Box(_)) | None => {}
        }
        let hit = hit?;
        let target = Target::of_key(hit.key()?)?;
        let Some(at) = self.caret_at(text, target, hit.offset()) else {
            let caret = self.caret();
            return Some((ByteRange::new(caret, caret), Aim::Stay));
        };
        let place = if matches!(target.part, Part::Cell { .. }) {
            Aim::In(target, at)
        } else {
            Aim::At(at)
        };
        let piece = self.ids.iter().position(|other| *other == target.id);
        let Some(piece) = piece.filter(|_| grain != Grain::Letter) else {
            return Some((ByteRange::new(at, at), place));
        };
        let place_of_field = if self.has_active_field(piece, target) {
            self.active.place
        } else {
            match target.part {
                Part::Cell { row, column } => Where::Cell(CellPlace { piece, row, column }),
                _ => Where::Piece(piece),
            }
        };
        let (origin, field) = self.field_at(text, place_of_field, at);
        let mut edit = edit_of(&field, &[]);
        if grain == Grain::Word {
            edit.set_caret(hit.offset());
            edit.apply_command(EditCmd::SelectWord, None, true, None, 0);
        } else {
            edit.set_selection(0, field.text.len());
        }
        let (from, to) = edit.range();
        let found = whole_units(ByteRange::new(from as u32, to as u32), &field);
        Some((origin.range(found)?, place))
    }
}

#[cfg(test)]
pub(super) mod tests;
