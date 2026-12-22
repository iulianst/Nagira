//! Putting a new file in place of an old one without losing what the old one had besides its text:
//! other hard links, owner and group, extended attributes, and on Windows its access rules,
//! streams and creation time.

use std::fs::File;
use std::io;
use std::path::Path;

/// Gives the file `new`, open at `new_path`, what `old` has besides its content. Returns false
/// when it cannot, or when `old` has other hard links: then only writing `old` where it is keeps
/// everything.
///
/// # Errors
///
/// Fails when `old` cannot be examined.
#[cfg(unix)]
pub fn carry_over(old: &Path, new: &File, new_path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::{MetadataExt, fchown};
    let (was, is) = (old.metadata()?, new.metadata()?);
    if was.nlink() > 1 {
        return Ok(false);
    }
    let owned = (was.uid(), was.gid()) == (is.uid(), is.gid())
        // Changing the owner can clear mode bits, so the mode is set again.
        || (fchown(new, Some(was.uid()), Some(was.gid())).is_ok()
            && new.set_permissions(was.permissions()).is_ok());
    Ok(owned && attributes::copy(old, new_path))
}

/// Gives the file `new`, open at `new_path`, what `old` has besides its content. Returns false
/// when it cannot, or when `old` has other hard links: then only writing `old` where it is keeps
/// everything.
///
/// # Errors
///
/// Fails when `old` cannot be examined, as when another program holds it.
#[cfg(windows)]
pub fn carry_over(old: &Path, _new: &File, _new_path: &Path) -> io::Result<bool> {
    // The rest is carried over by `rename_over`.
    Ok(windows::links(old)? == 1)
}

/// Renames `new` over `old`, which exists.
///
/// # Errors
///
/// Fails when the rename does. Both files are then as they were.
#[cfg(not(windows))]
pub fn rename_over(new: &Path, old: &Path) -> io::Result<()> {
    std::fs::rename(new, old)
}

/// Renames `new` over `old`, which exists, keeping the old file's access rules, attributes,
/// streams and creation time.
///
/// # Errors
///
/// Fails when Windows cannot replace the file. Both files are then usually as they were, but a
/// failure part way can leave none at `old`, so the caller checks before discarding `new`.
#[cfg(windows)]
pub fn rename_over(new: &Path, old: &Path) -> io::Result<()> {
    windows::replace(new, old)
}

/// Extended attributes, which on Linux hold the access control lists too.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
mod attributes {
    use std::ffi::{OsStr, OsString};
    use std::path::Path;

    /// Whether the system sets the attribute itself, and may refuse to let others do so.
    fn managed(name: &OsStr) -> bool {
        name == "security.selinux" || name == "com.apple.provenance"
    }

    /// Gives `new` exactly the attributes of `old`. False when that cannot be done.
    pub(super) fn copy(old: &Path, new: &Path) -> bool {
        let wanted: Vec<OsString> = match xattr::list(old) {
            Ok(names) => names.collect(),
            // A file system without attributes has none to lose.
            Err(err) => return err.kind() == std::io::ErrorKind::Unsupported,
        };
        // A new file can start with some its folder gives it, such as an access list.
        let extra_gone = xattr::list(new).is_ok_and(|present| {
            present
                .filter(|name| !wanted.contains(name) && !managed(name))
                .all(|name| xattr::remove(new, &name).is_ok())
        });
        extra_gone
            && wanted.iter().all(|name| {
                let Ok(value) = xattr::get(old, name) else {
                    return false;
                };
                // Setting a value the file has already can be refused, so it is compared first.
                xattr::get(new, name).is_ok_and(|present| present == value)
                    || value.is_some_and(|value| xattr::set(new, name, &value).is_ok())
                    || managed(name)
            })
    }
}

#[cfg(all(
    unix,
    not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))
))]
mod attributes {
    use std::path::Path;

    pub(super) fn copy(_old: &Path, _new: &Path) -> bool {
        true
    }
}

/// The two Windows calls the standard library does not offer.
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, ReplaceFileW,
    };

    /// The longest path Windows takes without the `\\?\` prefix, leaving room for a file name.
    const SHORT_PATH: usize = 248;

    /// How many names the file at `path` has.
    pub(super) fn links(path: &Path) -> io::Result<u32> {
        let file = File::open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for as long as `file` lives, and `info` is a valid place for
        // the structure the call fills in.
        let done = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(info.nNumberOfLinks)
    }

    /// Replaces `old` with `new`.
    pub(super) fn replace(new: &Path, old: &Path) -> io::Result<()> {
        let (new, old) = (wide(new)?, wide(old)?);
        // SAFETY: both paths are NUL-terminated and outlive the call, and the other arguments are
        // documented to be optional.
        let done = unsafe {
            ReplaceFileW(
                old.as_ptr(),
                new.as_ptr(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// `path` as Windows takes it: UTF-16, NUL-terminated, and prefixed when it is long.
    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let full = std::path::absolute(path)?;
        let units: Vec<u16> = full.as_os_str().encode_wide().collect();
        let text = full.to_string_lossy();
        let (prefix, skip) = if units.len() < SHORT_PATH || text.starts_with(r"\\?\") {
            ("", 0)
        } else if text.starts_with(r"\\") {
            (r"\\?\UNC\", 2)
        } else {
            (r"\\?\", 0)
        };
        Ok(prefix
            .encode_utf16()
            .chain(units.into_iter().skip(skip))
            .chain([0])
            .collect())
    }
}
