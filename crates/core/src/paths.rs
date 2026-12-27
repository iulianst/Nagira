//! The paths in the addresses of a document: which file they name, and whether it is on this computer.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use crate::signs::is_unseen;

/// Why an address has no path that can be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PathError {
    /// There is none, or it cannot be one: it is not UTF-8, or has a null character.
    NotText,
    /// It goes to another computer or a device.
    OtherComputer,
    /// It needs a folder to start from.
    NoFolder,
}

const FILE: &str = "file";
/// The folder where some systems connect to the computer that is named below it.
const NET: &str = "net";
/// How many names of the folder of a document a path to a folder `net` may not leave: `/home/ana`, `/Volumes/USB` and
/// `/net/server` have two.
const OWN_NAMES: usize = 2;

/// The scheme of `address`, if it has one. One letter is a drive.
pub(crate) fn scheme(address: &str) -> Option<&str> {
    let (scheme, _) = address.split_once(':')?;
    let is_scheme = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    is_scheme.then_some(scheme)
}

pub(crate) fn is_web(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

pub(crate) fn is_file(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case(FILE)
}

/// What is in `text` before the first of `ends`.
pub(crate) fn before<'a>(text: &'a str, ends: &[char]) -> &'a str {
    text.split(ends).next().unwrap_or_default()
}

/// The path of `address` without its `?…` and `#…`: takes off `file:`, then decodes. A computer that is named after
/// `file://` has to be this one.
pub(crate) fn own_path(address: &str) -> Result<String, PathError> {
    let address = before(address, &['?', '#']);
    let Some(rest) = scheme(address)
        .filter(|scheme| is_file(scheme))
        .map(|scheme| &address[scheme.len() + 1..])
    else {
        return decoded(address).ok_or(PathError::NotText);
    };
    let rest = decoded(rest).ok_or(PathError::NotText)?;
    let Some(after) = rest.strip_prefix("//") else {
        return Ok(rest);
    };
    let path = after.strip_prefix("localhost").unwrap_or(after);
    if path.is_empty() {
        return Err(PathError::NotText);
    }
    let in_root = path.strip_prefix('/').ok_or(PathError::OtherComputer)?;
    // `/C:/a.png` is a path on a drive.
    let is_drive = in_root.as_bytes().get(1) == Some(&b':');
    Ok(if is_drive { in_root } else { path }.to_owned())
}

/// Where the decoded `path` leads in a document in `folder`.
pub(crate) fn from_folder(path: &str, folder: Option<&Path>) -> Result<PathBuf, PathError> {
    if path.is_empty() || path.contains('\0') {
        return Err(PathError::NotText);
    }
    let own = Path::new(path);
    if leaves_computer(path) || (cfg!(unix) && goes_to_net(folder, own)) {
        return Err(PathError::OtherComputer);
    }
    match folder {
        Some(folder) => Ok(folder.join(own)),
        None if own.is_absolute() => Ok(own.to_path_buf()),
        None => Err(PathError::NoFolder),
    }
}

/// Whether `path` starts as one to another computer or a device of Windows does, on any system: `\\`, `//`, a mix of
/// them, or `\??\`.
fn leaves_computer(path: &str) -> bool {
    let is_separator = |c: Option<char>| matches!(c, Some('/' | '\\'));
    let mut start = path.chars();
    let (first, second) = (start.next(), start.next());
    is_separator(first) && (is_separator(second) || second == Some('?'))
}

/// Whether the way from `folder` along `path` can reach a computer below `/net/`. It reads text only: looking at the
/// file system is what connects. A folder `net` near the document is none, so what counts is that `path` leaves the
/// first names of `folder` too.
pub(crate) fn goes_to_net(folder: Option<&Path>, path: &Path) -> bool {
    let folder = folder.map(Path::to_string_lossy).unwrap_or_default();
    let path = path.to_string_lossy();
    let is_absolute = path.starts_with('/');
    let start = if is_absolute { "" } else { &*folder };
    names(start).chain(names(&path)).any(is_net) && leaves_own_names(&folder, &path, is_absolute)
}

/// The names in a path of Linux or a Mac.
fn names(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|name| !matches!(*name, "" | "."))
}

/// Whether `name` is that of the folder `net`. The file system of a Mac ignores the case and what is not seen.
fn is_net(name: &str) -> bool {
    let seen = name.chars().filter(|&c| !is_unseen(c));
    seen.map(|c| c.to_ascii_lowercase()).eq(NET.chars())
}

/// Whether `path` is outside the first names of `folder` at any step, also when it comes back: the system looks at each.
fn leaves_own_names(folder: &str, path: &str, is_absolute: bool) -> bool {
    let own: Vec<&str> = names(folder).take(OWN_NAMES).collect();
    let mut steps = names(path);
    if own.is_empty() || (is_absolute && !own.iter().all(|name| steps.next() == Some(name))) {
        return true;
    }
    let mut depth = if is_absolute {
        own.len()
    } else {
        names(folder).count()
    };
    steps.any(|step| {
        depth = if step == ".." { depth - 1 } else { depth + 1 };
        depth < own.len()
    })
}

/// The byte that the code at `at` in `text` stands for, such as the space of `%20`.
pub(crate) fn code_at(text: &str, at: usize) -> Option<u8> {
    let digits = text.get(at..at + 3)?.strip_prefix('%')?;
    let is_code = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_code
        .then(|| u8::from_str_radix(digits, 16).ok())
        .flatten()
}

/// `text` with each `%20` and the like decoded. `None` when that is not UTF-8.
pub(crate) fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = code_at(text, at);
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok()
}

/// `text` with codes such as `%20` for the characters that `is_coded` names by their place and themselves.
pub(crate) fn with_codes(text: &str, is_coded: impl Fn(usize, char) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        if !is_coded(at, c) {
            out.push(c);
            continue;
        }
        for byte in c.encode_utf8(&mut [0; 4]).bytes() {
            // Writing to a string does not fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}
