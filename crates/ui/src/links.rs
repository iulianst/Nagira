//! The links of Read mode.

pub(crate) mod menu;
pub(crate) mod open;
pub(crate) mod shown;

use std::sync::Arc;
use std::time::SystemTime;

use nagira_render::{Link, TaskBox};
use rune::{Cursor, El, PointerButton, PointerPress, Tx};

use crate::{State, tasks};
use open::{follow, target};
use shown::{By, Source, point};

/// What the id of a link starts with, before its place. That of a task box is a number alone.
const LINK_ID: &str = "link-";

/// How far from where the button went down it can come up on a picture, across or down, in points. It is as far as on a
/// link in a text. Farther is no click.
const CLICK_REACH: f32 = 4.0;

/// Which button of the mouse went down, when and where. A finger counts as the primary one.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Press {
    button: PointerButton,
    /// On the clock of Rune, in seconds.
    time: f64,
    /// In the window, in points.
    place: [f32; 2],
}

/// Where a link is on the page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Place {
    pub(crate) item: usize,
    /// The cell, if the item is a table.
    pub(crate) cell: Option<usize>,
    /// Which of the links there it is.
    pub(crate) number: usize,
}

impl Place {
    /// The address that the document has for the link.
    pub(crate) fn dest(self, s: &State) -> Option<Arc<str>> {
        let links = s.items.get(self.item)?.links(self.cell);
        links.get(self.number).map(|link| Arc::clone(&link.dest))
    }
}

/// `drawn`, the text of item and cell `at`, with these links and task boxes to click.
pub(crate) fn with_links(
    s: &State,
    at: (usize, Option<usize>),
    links: &[Link],
    boxes: &[TaskBox],
    drawn: El,
) -> El {
    let links = links.iter().enumerate().map(|(number, link)| {
        let range = link.range.start as usize..link.range.end as usize;
        rune::Link::new(range, link_id(at, number))
    });
    let mut all = tasks::box_links(s, boxes).chain(links).peekable();
    if all.peek().is_none() {
        return drawn;
    }
    let revision = s.items_revision;
    let drawn = all.fold(drawn, El::link);
    // On a phone a hold selects the word, and has no menu.
    let drawn = if s.phone.is_some() {
        drawn
    } else {
        with_menu(tell_pointed(drawn, at, revision), at, revision)
    };
    drawn.on_link(move |s: &mut State, id, tx| {
        // What came under the mouse since the first click of a double click is not what was clicked. Another document
        // can have come between the click and this.
        if s.items_revision == revision && !is_rest_of_click(s, tx) {
            press(s, at, id, tx);
        }
    })
}

/// `drawn`, which tells of the link in it that the mouse or the keyboard is on.
fn tell_pointed(drawn: El, at: (usize, Option<usize>), revision: u64) -> El {
    let source = Source {
        at,
        is_picture: false,
        revision,
    };
    let tell = move |s: &mut State, id: Option<&str>, by: By| {
        let dest = id.and_then(|id| place_of(at, id)?.dest(s));
        point(s, source, by, dest.as_deref());
    };
    drawn
        .on_link_hover(move |s: &mut State, id, _, _| tell(s, id, By::Mouse))
        .on_link_focus(move |s: &mut State, id, _, _| tell(s, id, By::Keys))
}

/// `drawn`, whose links and task boxes have a menu.
fn with_menu(drawn: El, at: (usize, Option<usize>), revision: u64) -> El {
    drawn.on_link_secondary(move |s: &mut State, id, press, tx| {
        if s.items_revision == revision {
            menu::open(s, place_of(at, id), Some(id), press, tx);
        }
    })
}

/// The id of the link with this `number` in the text of item and cell `at`. No other link of the page has it, so the
/// focus can go to it by its id.
fn link_id((item, cell): (usize, Option<usize>), number: usize) -> String {
    match cell {
        Some(cell) => format!("{LINK_ID}{item}-{cell}-{number}"),
        None => format!("{LINK_ID}{item}-{number}"),
    }
}

/// The link with this `id` in the text of item and cell `at`. None for a task box.
fn place_of((item, cell): (usize, Option<usize>), id: &str) -> Option<Place> {
    let (_, number) = id.strip_prefix(LINK_ID)?.rsplit_once('-')?;
    let number = number.parse().ok()?;
    Some(Place { item, cell, number })
}

/// `area`, which hears when a button of the mouse or a finger goes down anywhere in the window. Behind a dialog it hears
/// nothing. A press soon after the click that is remembered takes its place, so all of a row of quick clicks counts as
/// the rest of the first.
pub(crate) fn hear_presses(area: El) -> El {
    area.on_any_press(|s: &mut State, button, at, tx| {
        let time = tx.clock();
        let place = [at.window_x, at.window_y];
        s.last_press = Press {
            button,
            time,
            place,
        };
        let is_rest = |click| is_soon(click, time, tx);
        if s.link_click.is_some_and(is_rest) || is_expected(s.rest_from.take(), tx) {
            s.link_click = Some(time);
        }
        tx.live_only();
    })
}

/// Remembers that a click is handled now, since something else can be under the mouse after it. A key is no click.
pub(crate) fn remember_click(s: &mut State, tx: &Tx) {
    s.link_click = (!tx.by_keys()).then(|| tx.clock());
}

/// Does the same for the press that came last. What Rune answers about the page has no clock.
pub(crate) fn remember_press(s: &mut State) {
    s.link_click = Some(s.last_press.time);
}

/// Remembers that a press which comes soon is the rest of a double click: after a pick from a menu, or after the system
/// took an address. While a menu of the system is open or an address is opened, Rune draws nothing and its clock stands
/// still, so this takes the time of the day.
pub(crate) fn expect_rest(s: &mut State, tx: &Tx) {
    s.rest_from = Some(tx.wall_time());
}

/// Whether now is within the time of a double click after `from`.
fn is_expected(from: Option<SystemTime>, tx: &Tx) -> bool {
    from.and_then(|from| tx.wall_time().duration_since(from).ok())
        .is_some_and(|since| since.as_secs_f64() <= tx.double_click_interval())
}

/// Remembers that a question goes by itself now, since a click or a key that is on its way was meant for it.
pub(crate) fn ignore_presses(s: &mut State, tx: &Tx) {
    s.link_click = Some(tx.clock());
    s.question_end = s.link_click;
}

/// Whether a key that is pressed now was meant for a question that has just gone.
pub(crate) fn is_for_question(s: &State, tx: &Tx) -> bool {
    s.question_end
        .is_some_and(|end| is_soon(end, tx.clock(), tx))
}

/// Whether what is handled now is the rest of a double click that began on a link, or ended a dialog. As for the system,
/// the time until the button goes down again counts, not until it is up. The place does not count, since the mouse moves.
/// While another button is held, or its release got lost, Rune tells of no press, and a click counts.
pub(crate) fn is_rest_of_click(s: &State, tx: &Tx) -> bool {
    // A press beside a message comes without its point, and right when the button goes down. So does one of a screen
    // reader, but without a button.
    let is_press =
        tx.press_point().is_some() || !tx.by_keys() && is_soon(s.last_press.time, tx.clock(), tx);
    is_press
        && s.link_click
            .is_some_and(|click| is_soon(click, s.last_press.time, tx))
}

/// Whether `to` comes after `from` within the time of a double click.
fn is_soon(from: f64, to: f64, tx: &Tx) -> bool {
    (0.0..=tx.double_click_interval()).contains(&(to - from))
}

/// `picture`, which stands alone and is the link at `place`, to `dest`. It has no text for Rune to put a link on, so it
/// does all by itself that [`with_links`] does for a text.
pub(crate) fn picture_link(s: &State, place: Place, dest: &str, alt: &str, picture: El) -> El {
    let revision = s.items_revision;
    let name = if alt.trim().is_empty() {
        target(s, dest).address
    } else {
        alt.to_owned()
    };
    let follow_with = |button: PointerButton| {
        move |s: &mut State, tx: &mut Tx| {
            let is_click = !is_rest_of_click(s, tx) && !is_pulled(s, button, tx);
            if s.items_revision == revision && is_click {
                follow_at(s, place, tx);
            }
        }
    };
    let link = picture
        .role("link")
        .label(name)
        .cursor(Cursor::Pointer)
        .focusable(true)
        // As with a link in a text. Else the focus of a click goes to a button of the toolbar once this is out of view.
        .keyboard_focus_only()
        .press_on_return()
        .on_press(follow_with(PointerButton::Primary));
    if s.phone.is_some() {
        // A hold on a link in a text selects, and what lifts the finger after it opens nothing. So it is here.
        return link.on_long_press(|_: &mut State, _, tx: &mut Tx| tx.live_only());
    }
    let source = Source {
        at: (place.item, place.cell),
        is_picture: true,
        revision,
    };
    let tell = move |s: &mut State, is_on: bool, by: By| {
        let dest = place.dest(s).filter(|_| is_on);
        point(s, source, by, dest.as_deref());
    };
    link.on_middle_press(follow_with(PointerButton::Middle))
        .on_hover_change(move |s: &mut State, is_on, _| tell(s, is_on, By::Mouse))
        .on_focus_change(move |s: &mut State, is_on, _| tell(s, is_on, By::Keys))
        .on_secondary_press(move |s: &mut State, press: PointerPress, tx| {
            if s.items_revision == revision {
                menu::open(s, Some(place), None, press, tx);
            }
        })
}

/// Whether the mouse was pulled over a picture since `button` went down, which follows no link. A finger that pulls
/// scrolls, and a key or a screen reader has no place. While another button is held, the last press is that one's, and
/// where this one went down is not known: a click counts then.
fn is_pulled(s: &State, button: PointerButton, tx: &Tx) -> bool {
    let is_far = |at: rune::PointerEvent| {
        let [x, y] = s.last_press.place;
        (at.window_x - x).abs() > CLICK_REACH || (at.window_y - y).abs() > CLICK_REACH
    };
    s.last_press.button == button && !tx.touch_tap() && tx.press_point().is_some_and(is_far)
}

/// Goes where the link at `place` leads.
fn follow_at(s: &mut State, place: Place, tx: &mut Tx) {
    if let Some(dest) = place.dest(s) {
        remember_click(s, tx);
        follow(s, &dest, tx);
    }
}

/// Does what a click on the link or task box `id` in the text of item and cell `at` asks.
fn press(s: &mut State, at: (usize, Option<usize>), id: &str, tx: &mut Tx) {
    if let Some(place) = place_of(at, id) {
        follow_at(s, place, tx);
    } else if let Ok(start) = id.parse() {
        tasks::toggle(s, start, tx);
    }
}

#[cfg(test)]
mod code_tests;

#[cfg(test)]
mod file_tests;

#[cfg(test)]
mod hostile_tests;

#[cfg(test)]
mod picture_tests;

#[cfg(test)]
mod tests;
