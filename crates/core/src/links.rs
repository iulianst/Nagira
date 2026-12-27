//! Where the links of a document lead. A document can come from anybody, so this says what is refused, too.

use std::fmt;
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};

use crate::paths::{
    PathError, code_at, decoded, from_folder, is_file, is_web, own_path, scheme, with_codes,
};
use crate::signs::{is_unseen, is_word_sign};

/// The longest address that opens, in bytes.
const MAX_BYTES: usize = 8_192;
const MAX_PORT_DIGITS: usize = 5;
/// The ASCII signs that no address has as they are. A quotation mark could end it on the command line of a browser.
const UNSAFE_SIGNS: &str = "\\\"<>^[]{|}`";
/// How many characters of the site are shown, of what follows it, and at each end of an address without one.
const SHOWN_CHARS: usize = 300;
/// The fields of a mail address that stay. Another could name a file to send along.
const MAIL_FIELDS: [&str; 5] = ["to", "cc", "bcc", "subject", BODY];
/// The only field that can have line breaks.
const BODY: &str = "body";
const MARKDOWN_ENDS: [&str; 5] = [".md", ".markdown", ".mdown", ".mkd", ".mkdn"];

/// What the address of a link means.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkTarget {
    /// The one text that the box shows, the menu copies and a click sends.
    pub address: String,
    /// Where a click leads.
    pub goal: Result<Goal, Refusal>,
}

/// Where a click on a link leads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Goal {
    /// To the browser or the mail program.
    Web,
    /// To the heading with this name in the document. The start of the document has the empty name.
    Heading(String),
    /// To a Markdown file.
    File {
        /// Where it is.
        path: PathBuf,
        /// The name of the heading in it.
        heading: Option<String>,
    },
}

/// Why a link does not open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// The address is too long or damaged.
    Address,
    /// The name of the site has signs that such names do not have.
    Site,
    /// Another kind of address, such as `javascript:`.
    Scheme,
    /// A path to another computer or a device.
    OtherComputer,
    /// A path in a document without a folder.
    NoFolder,
    /// A path that is none of a Markdown file.
    NotMarkdown,
}

impl From<PathError> for Refusal {
    fn from(error: PathError) -> Self {
        match error {
            PathError::NotText => Self::NotMarkdown,
            PathError::OtherComputer => Self::OtherComputer,
            PathError::NoFolder => Self::NoFolder,
        }
    }
}

/// What the address `dest` of a link means in a document in `folder`. Nothing is looked up for it.
#[must_use]
pub fn link_target(dest: &str, folder: Option<&Path>) -> LinkTarget {
    let dest = dest.trim();
    let refusal = match opened(dest, folder) {
        Ok((address, goal)) if address.len() <= MAX_BYTES => {
            return LinkTarget {
                address,
                goal: Ok(goal),
            };
        }
        Ok(_) => Refusal::Address,
        Err(refusal) => refusal,
    };
    LinkTarget {
        address: seen(dest),
        goal: Err(refusal),
    }
}

/// The one address of `dest`, and where it leads.
fn opened(dest: &str, folder: Option<&Path>) -> Result<(String, Goal), Refusal> {
    if dest.len() > MAX_BYTES {
        return Err(Refusal::Address);
    }
    match scheme(dest) {
        Some(scheme) if is_web(scheme) => Ok((web_address(dest, scheme)?, Goal::Web)),
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto") => {
            Ok((mail_address(&dest[scheme.len() + 1..]), Goal::Web))
        }
        Some(scheme) if !is_file(scheme) => Err(Refusal::Scheme),
        _ => {
            let address = seen(dest);
            let goal = own_goal(&address, folder)?;
            Ok((address, goal))
        }
    }
}

/// `text` with codes for what is not seen, breaks the line or changes the direction of the text.
fn seen(text: &str) -> String {
    with_codes(text, |_, c| is_unseen(c))
}

/// `text` with codes for what cannot stand in an address after its site, as browsers do.
fn encoded(text: &str) -> String {
    with_codes(text, |at, c| {
        !c.is_ascii_graphic()
            || UNSAFE_SIGNS.contains(c)
            || (c == '%' && code_at(text, at).is_none())
    })
}

/// The one address of `dest`, whose scheme is `scheme`.
fn web_address(dest: &str, scheme: &str) -> Result<String, Refusal> {
    let rest = dest[scheme.len()..].strip_prefix("://");
    let rest = rest.ok_or(Refusal::Address)?;
    let (site, after) = rest.split_at(site_len(rest));
    check_site(site)?;
    let scheme = scheme.to_ascii_lowercase();
    Ok(format!("{scheme}://{site}{}", encoded(after)))
}

/// How long the site at the start of `text` is.
fn site_len(text: &str) -> usize {
    text.find(['/', '?', '#']).unwrap_or(text.len())
}

fn check_site(site: &str) -> Result<(), Refusal> {
    let (user, host) = site.rsplit_once('@').unwrap_or(("", site));
    let name_len = if host.starts_with('[') {
        host.find(']').map(|end| end + 1)
    } else {
        host.find(':')
    };
    let (name, port) = host.split_at(name_len.unwrap_or(host.len()));
    let is_refused = |c: char| c == ' ' || UNSAFE_SIGNS.contains(c) || is_unseen(c);
    if name.is_empty() || user.contains(is_refused) {
        return Err(Refusal::Address);
    }
    if !is_site_name(name) {
        return Err(Refusal::Site);
    }
    let is_port = |port: &str| {
        port.len() <= MAX_PORT_DIGITS && port.bytes().all(|digit| digit.is_ascii_digit())
    };
    if port.is_empty() || port.strip_prefix(':').is_some_and(is_port) {
        Ok(())
    } else {
        Err(Refusal::Address)
    }
}

/// Whether a site can have this name. The one place for the rule.
fn is_site_name(name: &str) -> bool {
    let inner = name
        .strip_prefix('[')
        .and_then(|name| name.strip_suffix(']'));
    if let Some(inner) = inner {
        return inner.parse::<Ipv6Addr>().is_ok();
    }
    name.chars()
        .all(|c| "-._".contains(c) || (is_word_sign(c) && !is_unseen(c)))
}

/// The one address of a mail to `rest`, which is what follows `mailto:`.
fn mail_address(rest: &str) -> String {
    let (to, fields) = rest.split_once('?').unwrap_or((rest, ""));
    // Some mail programs start a field at any `&`.
    let to = encoded(to).replace('&', "%26");
    let mut address = format!("mailto:{}", without_line_breaks(to));
    let mut sign = '?';
    for field in encoded(fields).split('&') {
        let name = field.split('=').next().unwrap_or_default();
        if !MAIL_FIELDS
            .iter()
            .any(|kept| name.eq_ignore_ascii_case(kept))
        {
            continue;
        }
        address.push(sign);
        sign = '&';
        if name.eq_ignore_ascii_case(BODY) {
            address.push_str(field);
        } else {
            address.push_str(&without_line_breaks(field.to_owned()));
        }
    }
    address
}

/// `encoded` without its line breaks. Each `%` in it starts a code, so what is left makes no new one.
fn without_line_breaks(encoded: String) -> String {
    ["%0D", "%0d", "%0A", "%0a"]
        .iter()
        .fold(encoded, |text, code| text.replace(code, ""))
}

/// Where `address` leads, which is a name in the document or a path.
fn own_goal(address: &str, folder: Option<&Path>) -> Result<Goal, Refusal> {
    let (file, name) = match address.split_once('#') {
        Some((file, name)) => (file, Some(name)),
        None => (address, None),
    };
    // A name that cannot be decoded is looked for as it is written.
    let heading = name.map(|name| decoded(name).unwrap_or_else(|| name.to_owned()));
    if let (true, Some(heading)) = (file.is_empty(), &heading) {
        return Ok(Goal::Heading(heading.clone()));
    }
    let own = own_path(file)?;
    let path = from_folder(&own, folder)?;
    if !is_markdown_file(&own, cfg!(windows)) {
        return Err(Refusal::NotMarkdown);
    }
    Ok(Goal::File {
        path,
        heading: heading.filter(|name| !name.is_empty()),
    })
}

/// Whether the decoded `path` of a link is that of a Markdown file. On Windows the `:` of a hidden part of a file and
/// the names of devices make it none.
fn is_markdown_file(path: &str, on_windows: bool) -> bool {
    let has_end = MARKDOWN_ENDS.iter().any(|end| {
        let start = path.len().checked_sub(end.len());
        start
            .and_then(|start| path.get(start..))
            .is_some_and(|own| own.eq_ignore_ascii_case(end))
    });
    has_end && !(on_windows && has_windows_name(path))
}

/// Whether `path` has a `:` that is not the one of a drive, or the name of a device.
fn has_windows_name(path: &str) -> bool {
    let is_drive = path.starts_with(|c: char| c.is_ascii_alphabetic())
        && matches!(path.as_bytes().get(1..3), Some(b":/" | b":\\"));
    let path = if is_drive { &path[2..] } else { path };
    path.contains(':') || path.split(['/', '\\']).any(is_device)
}

/// Whether Windows takes a file with this name for a device, whatever its end is.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    let is_number = |rest: &str| {
        let mut signs = rest.chars();
        let is_digit = |c: char| c.is_ascii_digit() || "¹²³".contains(c);
        signs.next().is_some_and(is_digit) && signs.next().is_none()
    };
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&&*stem)
        || ["COM", "LPT"]
            .iter()
            .any(|kind| stem.strip_prefix(kind).is_some_and(is_number))
}

/// An address as the box shows it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ShownAddress {
    /// The scheme and the site, without a name and a password. Empty when the address has none.
    pub site: String,
    /// What follows the site, or all of an address without one.
    pub rest: String,
}

impl fmt::Display for ShownAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.site, self.rest)
    }
}

/// How `address`, the one of a [`LinkTarget`], is shown. A long one is cut, but the end of its site stays: it tells
/// whose it is.
#[must_use]
pub fn shown_address(address: &str) -> ShownAddress {
    let web = scheme(address)
        .filter(|scheme| is_web(scheme))
        .and_then(|scheme| Some((scheme, address[scheme.len()..].strip_prefix("://")?)));
    let Some((scheme, after)) = web else {
        return ShownAddress {
            site: String::new(),
            rest: without_middle(address),
        };
    };
    let (site, rest) = after.split_at(site_len(after));
    let site = match site.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://…@{host}"),
        None => format!("{scheme}://{site}"),
    };
    let end = last_chars(&site);
    let start = first_chars(rest);
    ShownAddress {
        site: if end == site {
            site
        } else {
            format!("…{end}")
        },
        rest: if start == rest {
            rest.to_owned()
        } else {
            format!("{start}…")
        },
    }
}

/// `text`, or its two ends when it is longer than both.
fn without_middle(text: &str) -> String {
    let start = first_chars(text);
    let rest = &text[start.len()..];
    let end = last_chars(rest);
    if end == rest {
        text.to_owned()
    } else {
        format!("{start}…{end}")
    }
}

fn first_chars(text: &str) -> &str {
    let end = text.char_indices().nth(SHOWN_CHARS);
    &text[..end.map_or(text.len(), |(at, _)| at)]
}

fn last_chars(text: &str) -> &str {
    let start = text.char_indices().rev().nth(SHOWN_CHARS - 1);
    &text[start.map_or(0, |(at, _)| at)..]
}

#[cfg(test)]
mod tests;
