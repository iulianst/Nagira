//! What a click on a link does.

use std::path::Path;

use nagira_core::links::{Goal, LinkTarget, Refusal, ShownAddress, link_target, shown_address};
use nagira_i18n::Message;
use nagira_render::heading_named;
use rune::{OpenUrlError, Tx};

use crate::State;
use crate::view::item_key;

/// The name that leads to the start of a document, if no heading has it.
const TOP: &str = "top";

/// The sign that is not seen and reads from left to right, as a letter does.
const LEFT_TO_RIGHT_MARK: &str = "\u{200e}";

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
        Ok(Goal::File { .. }) => return,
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

/// Scrolls to the heading with this name, or to the start of the document for an empty one. Returns whether there is one.
fn go_to_name(s: &State, name: &str, tx: &mut Tx) -> bool {
    let heading = if name.is_empty() {
        None
    } else {
        heading_named(&s.items, name)
    };
    if let Some(item) = heading {
        tx.scroll_key_to(item_key(s, item), 0.0);
        return true;
    }
    let is_start = name.is_empty() || name.eq_ignore_ascii_case(TOP);
    if is_start {
        tx.scroll_to_y("doc", 0.0);
    }
    is_start
}
