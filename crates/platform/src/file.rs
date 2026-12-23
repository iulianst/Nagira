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
/// Fails when `old` cannot be examined, as when another program holds it for more than a moment.
#[cfg(windows)]
pub fn carry_over(old: &Path, _new: &File, _new_path: &Path) -> io::Result<bool> {
    // The rest is carried over by `rename_over`.
    Ok(windows::when_free(&[old], || windows::links(old))? == 1)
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
/// Fails when Windows cannot replace the file, as when another program holds it for more than a moment.
/// Both files are then usually as they were, but a failure part way can leave none at `old`, so the
/// caller checks before discarding `new`.
#[cfg(windows)]
pub fn rename_over(new: &Path, old: &Path) -> io::Result<()> {
    windows::when_free(&[old, new], || windows::replace(new, old))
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
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, ReplaceFileW,
    };

    use crate::holders::describe;

    /// The longest path Windows takes without the `\\?\` prefix, leaving room for a file name.
    const SHORT_PATH: usize = 248;

    /// How long to wait before each new try of a file that is in use: about a second in all.
    const WAITS: [u64; 7] = [10, 20, 40, 80, 160, 320, 400];

    /// Does `action`, again after a moment when one of `files` is in use, and logs which programs have it
    /// open. Virus scanners, search tools and other editors hold a file for a moment, often just after it
    /// was written. These errors leave the files as they were; others that `ReplaceFileW` gives do not,
    /// and are not tried again.
    pub(super) fn when_free<T>(
        files: &[&Path],
        action: impl Fn() -> io::Result<T>,
    ) -> io::Result<T> {
        for (index, wait) in WAITS.into_iter().enumerate() {
            match action() {
                Err(err) if is_in_use(&err) => {
                    // The first try says who it was, and the last wait who still is.
                    if index == 0 || index + 1 == WAITS.len() {
                        log_holders(files, &err);
                    }
                    std::thread::sleep(Duration::from_millis(wait));
                }
                done => return done,
            }
        }
        action()
    }

    fn is_in_use(err: &io::Error) -> bool {
        let codes = [
            ERROR_ACCESS_DENIED,
            ERROR_SHARING_VIOLATION,
            ERROR_UNABLE_TO_REMOVE_REPLACED,
        ];
        err.raw_os_error()
            .is_some_and(|code| codes.contains(&code.cast_unsigned()))
    }

    fn log_holders(files: &[&Path], err: &io::Error) {
        for file in files {
            let holders = wide(file).map_or_else(|err| err.to_string(), |path| describe(&[path]));
            tracing::warn!(
                "cannot replace yet: {err}; {} is open in {holders}",
                file.display()
            );
        }
    }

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
    pub(super) fn wide(path: &Path) -> io::Result<Vec<u16>> {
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

#[cfg(all(test, windows))]
mod tests {
    use std::cell::Cell;
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{carry_over, rename_over, windows};
    use crate::holders::describe;

    /// `FILE_SHARE_READ | FILE_SHARE_WRITE`: others can read and write the file, but not replace it.
    const NO_DELETE: u32 = 3;
    const NO_SHARING: u32 = 0;

    /// A folder with a file `old` and a file `new`, removed at the end of the test.
    struct Files(PathBuf);

    impl Files {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("nagira-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).expect("a folder");
            fs::write(folder.join("old"), "old").expect("the old file");
            fs::write(folder.join("new"), "new").expect("the new file");
            Self(folder)
        }

        fn old(&self) -> PathBuf {
            self.0.join("old")
        }

        fn new_file(&self) -> PathBuf {
            self.0.join("new")
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hold(path: &Path, sharing: u32) -> File {
        let mut options = OpenOptions::new();
        options.read(true).share_mode(sharing);
        options.open(path).expect("the file opens")
    }

    /// Lets go of the file after a moment, as a virus scanner does.
    fn let_go_soon(held: File) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(held);
        });
    }

    #[test]
    fn a_file_that_is_held_for_a_moment_is_replaced() {
        for held in ["old", "new"] {
            let files = Files::new(&format!("moment-{held}"));
            let_go_soon(hold(&files.0.join(held), NO_DELETE));
            rename_over(&files.new_file(), &files.old()).expect("it is replaced");
            assert_eq!(fs::read_to_string(files.old()).expect("the file"), "new");
            assert!(!files.new_file().exists());
        }
    }

    #[test]
    fn a_file_that_nobody_can_open_for_a_moment_is_examined() {
        let files = Files::new("examined");
        let new = File::open(files.new_file()).expect("the new file");
        let_go_soon(hold(&files.old(), NO_SHARING));
        assert!(carry_over(&files.old(), &new, &files.new_file()).expect("it is examined"));
    }

    #[test]
    fn only_errors_that_change_no_file_are_tried_again() {
        // The last two are ERROR_UNABLE_TO_MOVE_REPLACEMENT and ERROR_UNABLE_TO_MOVE_REPLACEMENT_2.
        for (code, tries) in [(5, 3), (32, 3), (1175, 3), (1176, 1), (1177, 1)] {
            let count = Cell::new(0);
            let done = windows::when_free(&[], || {
                count.set(count.get() + 1);
                if count.get() < 3 {
                    Err(io::Error::from_raw_os_error(code))
                } else {
                    Ok(())
                }
            });
            assert_eq!((count.get(), done.is_ok()), (tries, tries == 3), "{code}");
        }
    }

    #[test]
    fn the_program_that_has_a_file_open_is_named() {
        let files = Files::new("named");
        let path = windows::wide(&files.old()).expect("the path");
        let own = format!("(process {})", std::process::id());
        let held = hold(&files.old(), NO_DELETE);
        let holders = describe(std::slice::from_ref(&path));
        assert!(holders.contains(&own), "{holders}");
        drop(held);
        let holders = describe(&[path]);
        assert!(!holders.contains(&own), "{holders}");
    }

    #[test]
    fn a_file_that_stays_held_is_an_error_and_both_files_stay() {
        let files = Files::new("stays");
        let held = hold(&files.old(), NO_DELETE);
        rename_over(&files.new_file(), &files.old()).expect_err("it is held");
        drop(held);
        assert_eq!(fs::read_to_string(files.old()).expect("the file"), "old");
        assert_eq!(
            fs::read_to_string(files.new_file()).expect("the copy"),
            "new"
        );
    }
}
