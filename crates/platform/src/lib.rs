//! What differs between operating systems: the config folder, the bytes of a path, what a file
//! keeps when it is replaced, downloads, and the memory the process has used. This is the only crate that asks
//! which system it is built for, and the only one with `unsafe`.

#![deny(unsafe_code)]

mod file;
mod gpu;
#[cfg(windows)]
mod holders;
mod web;

pub use file::{carry_over, rename_over};
pub use gpu::gpu_crashes;
pub use web::download;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The app's config folder: `Nagira` in the user's config location. `None` when the platform's
/// config location cannot be found from the environment, so nothing is saved.
#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)?
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    } else {
        match xdg_config(std::env::var_os("XDG_CONFIG_HOME")) {
            Some(config) => config,
            None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
        }
    };
    Some(base.join("Nagira"))
}

/// The folder `XDG_CONFIG_HOME` names. The XDG specification says to ignore a value that is empty
/// or relative.
fn xdg_config(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

/// The bytes that name `path`: on Unix exactly those the file system holds.
#[cfg(unix)]
#[must_use]
pub fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

/// The path [`path_bytes`] gave `bytes` for.
#[cfg(unix)]
#[must_use]
pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(OsString::from_vec(bytes))
}

/// The bytes that name `path`, as UTF-8. A Windows name that is not valid Unicode loses the
/// units that are not.
#[cfg(not(unix))]
#[must_use]
pub fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

/// The path [`path_bytes`] gave `bytes` for.
#[cfg(not(unix))]
#[must_use]
pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
    PathBuf::from(text)
}

/// The peak resident memory of this process, in kB, where the system reports it.
#[must_use]
pub fn peak_memory_kb() -> Option<u64> {
    if cfg!(any(target_os = "linux", target_os = "android")) {
        peak_from_status(&std::fs::read_to_string("/proc/self/status").ok()?)
    } else {
        None
    }
}

/// The `VmHWM` value of a `/proc/<pid>/status` text, in kB.
fn peak_from_status(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_relative_xdg_config_home_is_ignored() {
        assert_eq!(xdg_config(Some("".into())), None);
        assert_eq!(xdg_config(Some("relative".into())), None);
        let absolute = std::env::temp_dir();
        assert_eq!(xdg_config(Some(absolute.clone().into())), Some(absolute));
    }

    #[test]
    fn a_path_reads_back_from_its_bytes() {
        let path = Path::new("notes/a b.md");
        assert_eq!(path_from_bytes(path_bytes(path)), path);
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_utf8_reads_back() {
        let path = path_from_bytes(vec![b'/', 0xE9, b'.', b'm', b'd']);
        assert_eq!(path_bytes(&path), [b'/', 0xE9, b'.', b'm', b'd']);
    }

    #[test]
    fn the_peak_memory_is_read_from_the_status_text() {
        let status = "Name:\tnagira\nVmRSS:\t  90000 kB\nVmHWM:\t  123456 kB\nThreads:\t4\n";
        assert_eq!(peak_from_status(status), Some(123_456));
        assert_eq!(peak_from_status("VmRSS:\t1 kB\n"), None);
    }
}
