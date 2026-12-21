//! Writes a document's text back to its file, byte for byte.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::CoreError;

/// The UTF-8 byte-order mark, as the three bytes `EF BB BF`.
const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Writes `text` to `path`, with the UTF-8 byte-order mark first when `has_bom`. The bytes go to a
/// temporary file beside `path` that then replaces it, so a failed write leaves the old file
/// whole. The permissions of an existing file are kept.
///
/// # Errors
///
/// Fails when the temporary file cannot be written or put in place. The old file is left whole.
pub fn write(path: &Path, has_bom: bool, text: &str) -> Result<(), CoreError> {
    let temp = temp_path(path);
    let result = write_temp(&temp, path, has_bom, text);
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// The hidden file a save is written to before it replaces `path`.
fn temp_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or(OsStr::new("document"));
    path.with_file_name(format!(".{}.nagira-save", name.to_string_lossy()))
}

/// Writes the bytes to `temp`, then renames it over `path`.
fn write_temp(temp: &Path, path: &Path, has_bom: bool, text: &str) -> Result<(), CoreError> {
    let bom: &[u8] = if has_bom { UTF8_BOM } else { &[] };
    let write_err = |source| CoreError::Write {
        path: path.to_path_buf(),
        source,
    };
    fs::write(temp, [bom, text.as_bytes()].concat()).map_err(write_err)?;
    if let Ok(meta) = fs::metadata(path) {
        fs::set_permissions(temp, meta.permissions()).map_err(write_err)?;
    }
    fs::rename(temp, path).map_err(write_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nagira-save-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch folder");
        dir.join("doc.md")
    }

    #[test]
    fn an_unedited_file_saves_to_the_same_bytes() {
        let bytes = [
            &[0xEF, 0xBB, 0xBF][..],
            b"# Title\r\n\nmixed endings\nno final newline   ",
        ]
        .concat();
        let path = scratch("identical");
        fs::write(&path, &bytes).expect("write");
        let source = Source::load(&path).expect("loads");
        write(&path, source.has_bom(), source.text()).expect("saves");
        assert_eq!(fs::read(&path).expect("reads"), bytes);
    }

    #[test]
    fn the_bom_is_written_only_when_the_file_had_one() {
        let path = scratch("bom-off");
        write(&path, false, "plain").expect("saves");
        assert_eq!(fs::read(&path).expect("reads"), b"plain");
        write(&path, true, "marked").expect("saves");
        assert_eq!(
            fs::read(&path).expect("reads"),
            [UTF8_BOM, b"marked"].concat()
        );
    }

    #[test]
    fn a_save_leaves_no_temporary_file_behind() {
        let path = scratch("no-temp");
        write(&path, false, "text").expect("saves");
        let entries: Vec<_> = fs::read_dir(path.parent().expect("folder"))
            .expect("lists")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(entries, [OsStr::new("doc.md")]);
    }

    #[test]
    fn a_failed_save_reports_the_path_and_keeps_the_old_file() {
        let path = scratch("failed");
        fs::write(&path, "kept").expect("write");
        let missing_folder = path.parent().expect("folder").join("gone").join("doc.md");
        let err = write(&missing_folder, false, "lost").unwrap_err();
        assert!(matches!(err, CoreError::Write { .. }), "{err}");
        assert_eq!(fs::read(&path).expect("reads"), b"kept");
    }
}
