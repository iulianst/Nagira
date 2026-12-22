//! Nagira core: the document as raw bytes, and the newtypes everything else keys on.
//!
//! The bytes on disk are the only source of truth. Loading never rewrites, normalizes or
//! re-encodes them; detection (BOM) only reports, it never converts. Saving writes the text back
//! with the BOM it had, so an unedited file keeps its bytes. Byte ranges in this crate key the
//! *text* slice: the UTF-8 bytes of the document without a leading BOM, because the BOM is document
//! metadata, not Markdown content.

#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use thiserror::Error;

pub mod newline;
pub mod open_files;
pub mod save;
pub mod settings;

/// The app's config folder: `Nagira` in the user's config location. `None` when the platform's
/// config location cannot be found from the environment, so nothing is saved.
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
fn xdg_config(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

/// The UTF-8 byte-order mark, as the three bytes `EF BB BF`.
const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// A half-open range of source bytes, `[start, end)`, counted in UTF-8 bytes.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ByteRange {
    /// First byte of the range, inclusive.
    pub start: u32,
    /// One past the last byte of the range, exclusive.
    pub end: u32,
}

impl ByteRange {
    /// The range covering `[start, end)`.
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    /// How many bytes the range covers.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end - self.start
    }

    /// Whether the range covers no bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.end <= self.start
    }

    /// Whether `offset` falls inside the range.
    #[must_use]
    pub const fn contains(self, offset: u32) -> bool {
        self.start <= offset && offset < self.end
    }

    /// Converts a parser range (`Range<usize>`), rejecting documents above 4 GiB,
    /// which `u32` byte ranges cannot address.
    ///
    /// # Errors
    ///
    /// Fails with [`CoreError::TooLarge`] when either end is above `u32::MAX`.
    pub fn from_range(range: std::ops::Range<usize>) -> Result<Self, CoreError> {
        let start = u32::try_from(range.start).map_err(|_| CoreError::TooLarge)?;
        let end = u32::try_from(range.end).map_err(|_| CoreError::TooLarge)?;
        Ok(Self { start, end })
    }
}

/// Why a document could not be loaded.
#[derive(Debug, Error)]
pub enum CoreError {
    /// The file could not be read from disk.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The path that could not be read.
        path: PathBuf,
        /// The underlying OS error.
        source: std::io::Error,
    },
    /// The file's bytes are not valid UTF-8; Markdown is defined in UTF-8.
    #[error("{} is not valid UTF-8", path.display())]
    NotUtf8 {
        /// The path whose bytes are not UTF-8.
        path: PathBuf,
    },
    /// The document is larger than 4 GiB, which `u32` byte ranges cannot address.
    #[error("document is larger than 4 GiB")]
    TooLarge,
    /// A file could not be written to disk.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The path that could not be written.
        path: PathBuf,
        /// The underlying OS error.
        source: std::io::Error,
    },
}

/// A document as loaded from disk: the raw bytes, untouched.
#[derive(Debug)]
pub struct Source {
    bytes: Vec<u8>,
}

impl Source {
    /// Reads `path` byte-exact. Fails only when the file cannot be read or is not UTF-8.
    ///
    /// # Errors
    ///
    /// Fails with [`CoreError::Read`] when the file cannot be read, and with
    /// [`CoreError::NotUtf8`] when its bytes are not UTF-8.
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        let bytes = fs::read(path).map_err(|source| CoreError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        std::str::from_utf8(&bytes).map_err(|_| CoreError::NotUtf8 {
            path: path.to_path_buf(),
        })?;
        Ok(Self { bytes })
    }

    /// The raw bytes, exactly as on disk, BOM included when present.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The Markdown text for parsing: UTF-8, without a leading BOM when present.
    ///
    /// # Panics
    ///
    /// Never: `load` checked the bytes are UTF-8, and nothing else sets them.
    #[must_use]
    pub fn text(&self) -> &str {
        match self.bytes.strip_prefix(UTF8_BOM) {
            Some(rest) => std::str::from_utf8(rest).expect("UTF-8 validated at load"),
            None => std::str::from_utf8(&self.bytes).expect("UTF-8 validated at load"),
        }
    }

    /// Whether the file starts with a UTF-8 BOM.
    #[must_use]
    pub fn has_bom(&self) -> bool {
        self.bytes.starts_with(UTF8_BOM)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join("nagira-core-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn an_empty_or_relative_xdg_config_home_is_ignored() {
        assert_eq!(xdg_config(Some("".into())), None);
        assert_eq!(xdg_config(Some("relative".into())), None);
        let absolute = std::env::temp_dir();
        assert_eq!(xdg_config(Some(absolute.clone().into())), Some(absolute));
    }

    #[test]
    fn load_keeps_the_bytes_exact() {
        let bytes = b"# Title\r\n\r\nbody text\r\n";
        let path = temp_file("exact.md", bytes);
        let source = Source::load(&path).unwrap();
        assert_eq!(source.as_bytes(), bytes);
        assert_eq!(source.text(), "# Title\r\n\r\nbody text\r\n");
        assert!(!source.has_bom());
    }

    #[test]
    fn a_bom_is_detected_and_kept_out_of_the_text() {
        let bytes = [UTF8_BOM, b"# Title"].concat();
        let path = temp_file("bom.md", &bytes);
        let source = Source::load(&path).unwrap();
        assert!(source.has_bom());
        assert_eq!(source.as_bytes(), &bytes);
        assert_eq!(source.text(), "# Title");
    }

    #[test]
    fn invalid_utf8_is_rejected_with_a_clear_error() {
        let path = temp_file("bad.md", &[0xFF, 0xFE, 0x00]);
        let err = Source::load(&path).unwrap_err();
        assert!(matches!(err, CoreError::NotUtf8 { .. }), "{err}");
        assert!(err.to_string().contains("bad.md"));
    }

    #[test]
    fn missing_files_report_the_path() {
        let err = Source::load(Path::new("does/not/exist.md")).unwrap_err();
        assert!(matches!(err, CoreError::Read { .. }), "{err}");
    }

    #[test]
    fn byte_ranges_slice_the_text() {
        let range = ByteRange::from_range(2..7).unwrap();
        assert_eq!(range.len(), 5);
        assert!(range.contains(2));
        assert!(!range.contains(7));
        let text = "xxTitlexx";
        assert_eq!(
            &text.as_bytes()[range.start as usize..range.end as usize],
            b"Title"
        );
    }
}
