//! What a click on a link does.

use std::path::{Path, PathBuf};

use nagira_core::links::{Goal, LinkTarget, Refusal, ShownAddress, link_target, shown_address};
use nagira_i18n::Message;
use nagira_render::{Item, heading_named};
use rune::{OpenUrlError, Tx};

use crate::changes::set_missing;
use crate::dialog::Next;
use crate::files::{Purpose, request_load, supersede};
use crate::io::{FileKind, Job};
use crate::mode::Mode;
use crate::view::item_key;
use crate::{State, edits, undo};

/// The name that leads to the start of a document, if no heading has it.
const TOP: &str = "top";

/// The sign that is not seen and reads from left to right, as a letter does.
const LEFT_TO_RIGHT_MARK: &str = "\u{200e}";

/// What a link asks for besides its file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Followed {
    /// The name of the heading to go to. Without one it is the start.
    pub heading: Option<String>,
    /// The address as a message shows it.
    pub shown: String,
}

/// What the address `dest` of a link means in the shown document.
pub(crate) fn target(s: &State, dest: &str) -> LinkTarget {
    link_target(dest, s.shown_path().and_then(Path::parent))
}

/// Goes where a link with the address `dest` leads, or says why not.
pub(crate) fn follow(s: &mut State, dest: &str, tx: &mut Tx) {
    let LinkTarget { address, goal } = target(s, dest);
    let failure = match goal {
        Ok(Goal::Web) => {
            open_address(s, &address, tx);
            return;
        }
        Ok(Goal::Heading(name)) if go_to_name(s, &name, tx) => return,
        Ok(Goal::Heading(_)) => Message::HeadingNotFound,
        // A phone hands over single documents, without their folders.
        Ok(Goal::File { .. }) if s.phone.is_some() => Message::NoFolder,
        Ok(Goal::File { path, heading }) => {
            let shown = in_message(&address);
            look_up(s, tx, path, Followed { heading, shown });
            return;
        }
        Err(refusal) => message_of(refusal),
    };
    s.report(failure, &in_message(&address));
}

/// `address` as a message shows it. The marks around each site keep what follows it behind it, whatever the two are made
/// of: the first letter says where a text starts, and digits go with the letters before them.
fn in_message(address: &str) -> String {
    let ShownAddress { site, rest } = shown_address(address);
    if site.is_empty() {
        return rest;
    }
    format!("{LEFT_TO_RIGHT_MARK}{site}{LEFT_TO_RIGHT_MARK}{rest}")
}

/// Why a link does not open.
fn message_of(refusal: Refusal) -> Message {
    match refusal {
        Refusal::Address => Message::AddressFailed,
        Refusal::Site => Message::SiteName,
        Refusal::Scheme => Message::AddressKind,
        Refusal::OtherComputer => Message::OtherComputer,
        Refusal::NoFolder => Message::NoFolder,
        Refusal::NotMarkdown => Message::OnlyMarkdown,
    }
}

/// Hands `address` to the browser or the mail program.
fn open_address(s: &mut State, address: &str, tx: &mut Tx) {
    let own = address.to_owned();
    let asked = tx.open_url_then(address, move |s: &mut State, opened, _| {
        report_unopened(s, &own, &opened);
    });
    report_unopened(s, address, &asked);
}

pub(super) fn report_unopened(s: &mut State, address: &str, opened: &Result<(), OpenUrlError>) {
    if opened.is_err() {
        s.report(Message::AddressFailed, &in_message(address));
    }
}

/// Asks for the one name of the file at `path`, and what is there. [`resolved`] takes the answer.
fn look_up(s: &mut State, tx: &mut Tx, path: PathBuf, followed: Followed) {
    let number = supersede(s);
    let job = Job::Resolve {
        path,
        number,
        followed: Some(followed),
    };
    s.submit(tx, job);
}

/// Goes on with a link to a file once its one name `path` is known, and what is there.
pub(crate) fn resolved(
    s: &mut State,
    tx: &mut Tx,
    path: PathBuf,
    kind: FileKind,
    followed: Followed,
) {
    // The document that is shown is there, whatever became of its file.
    let failure = match kind {
        _ if is_shown(s, &path) => None,
        FileKind::Plain => None,
        FileKind::Gone => {
            set_missing(s, &path, true);
            Some(Message::FileNotFound)
        }
        FileKind::Other => Some(Message::OnlyMarkdown),
    };
    match failure {
        Some(failure) => s.report(failure, &followed.shown),
        None => edits::leave_or_run(s, tx, Next::Follow(path, followed)),
    }
}

/// Whether the document of the file at `path` is shown.
fn is_shown(s: &State, path: &Path) -> bool {
    s.doc.is_some() && s.shown_path() == Some(path)
}

/// Opens the file at `path` for a link. The file that is shown already is not read again. It only goes to the heading,
/// and not at all in the modes that have no links.
pub(crate) fn open_followed(s: &mut State, tx: &mut Tx, path: PathBuf, followed: Followed) {
    if !is_shown(s, &path) {
        request_load(s, tx, path, Purpose::Follow(followed));
    } else if s.mode == Mode::Read && !go_to_name(s, followed.name(), tx) {
        s.report(Message::HeadingNotFound, &followed.shown);
    }
}

impl Followed {
    /// The name to go to, which is empty for the start.
    fn name(&self) -> &str {
        self.heading.as_deref().unwrap_or_default()
    }
}

/// Goes to the heading in the file that was opened, in the mode that it opened in, or to its start.
pub(crate) fn show_heading(s: &mut State, tx: &mut Tx, followed: &Followed) {
    let spot = spot_of(s, followed.name());
    match spot {
        Some(Spot::Item(item)) if s.mode != Mode::Read => put_caret_at(s, item, tx),
        _ => scroll_to(s, spot.unwrap_or(Spot::Start), tx),
    }
    if spot.is_none() {
        s.report(Message::HeadingNotFound, &followed.shown);
    }
}

/// Puts the caret at the start of the heading `item` and scrolls to it.
fn put_caret_at(s: &mut State, item: usize, tx: &mut Tx) {
    if let (Some(Item::Row(row)), Some(doc)) = (s.items.get(item), &mut s.doc) {
        doc.set_caret(row.source.start as usize);
        s.open_page();
        // The field can have the focus already, and then a new caret alone scrolls nothing.
        s.on_return(tx, undo::show_caret);
    }
}

/// A place in the shown document that a name leads to.
#[derive(Clone, Copy)]
enum Spot {
    Start,
    /// The heading that is this item.
    Item(usize),
}

/// Where `name` leads: to the heading with this name, or to the start for an empty one, and for `top` if no heading has
/// it.
fn spot_of(s: &State, name: &str) -> Option<Spot> {
    if name.is_empty() {
        return Some(Spot::Start);
    }
    let heading = heading_named(&s.items, name).map(Spot::Item);
    heading.or_else(|| name.eq_ignore_ascii_case(TOP).then_some(Spot::Start))
}

fn scroll_to(s: &State, spot: Spot, tx: &mut Tx) {
    match spot {
        Spot::Start => tx.scroll_to_y("doc", 0.0),
        Spot::Item(item) => tx.scroll_key_to(item_key(s, item), 0.0),
    }
}

/// Scrolls to where `name` leads. Returns whether it leads anywhere.
fn go_to_name(s: &State, name: &str, tx: &mut Tx) -> bool {
    let spot = spot_of(s, name);
    if let Some(spot) = spot {
        scroll_to(s, spot, tx);
    }
    spot.is_some()
}
