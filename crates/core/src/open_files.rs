//! The files the app had open, kept so they reopen at the next start. One line per file: the time
//! it was opened, in seconds since the Unix epoch, a tab, then the path. A damaged line is skipped. A path that cannot stand in a line of
//! text is percent-escaped.
//! Nothing here checks that a file still exists: a file that is gone stays in the list.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::{CoreError, save};

/// A file the app had open: its path and when it was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFile {
    pub path: PathBuf,
    /// Seconds since the Unix epoch.
    pub opened_at: u64,
}

/// The one name a file is listed and watched under: absolute, so it means the same from any
/// working folder, with links followed and the letter case the file system reports. Of a file that
/// is gone, that goes for its folder. A path that cannot be made absolute is kept as given.
#[must_use]
pub fn resolve(path: &Path) -> PathBuf {
    fs::canonicalize(path)
        .or_else(|err| canonical_gone(path).ok_or(err))
        .map(without_verbatim)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// The canonical path of a file that is not in its folder.
fn canonical_gone(path: &Path) -> Option<PathBuf> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    let folder = fs::canonicalize(folder.unwrap_or(Path::new("."))).ok()?;
    Some(folder.join(path.file_name()?))
}

/// Windows canonical paths start with `\\?\`, which is noise to read. It goes when the rest is a
/// drive path, or a network share, which `\\?\UNC\` spells the long way.
fn without_verbatim(path: PathBuf) -> PathBuf {
    let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) else {
        return path;
    };
    if let Some(share) = rest.strip_prefix(r"UNC\") {
        PathBuf::from(format!(r"\\{share}"))
    } else if rest.as_bytes().get(1) == Some(&b':') {
        PathBuf::from(rest)
    } else {
        path
    }
}

/// How paths are turned into the bytes the list stores and back. The platform layer supplies it,
/// since a path is bytes on one system and Unicode on another.
#[derive(Clone, Copy, Debug)]
pub struct PathBytes {
    pub encode: fn(&Path) -> Vec<u8>,
    pub decode: fn(Vec<u8>) -> PathBuf,
}

/// Ends the time of a line whose path is percent-escaped, because it cannot stand in a line of
/// text as it is.
const ESCAPED: char = 'e';

/// The text form: one line per file, in list order.
#[must_use]
pub fn to_text(files: &[OpenFile], paths: PathBytes) -> String {
    use std::fmt::Write;
    files.iter().fold(String::new(), |mut text, file| {
        let bytes = (paths.encode)(&file.path);
        let _ = match std::str::from_utf8(&bytes) {
            Ok(plain) if !plain.contains(['\n', '\r']) => {
                writeln!(text, "{}\t{plain}", file.opened_at)
            }
            _ => writeln!(text, "{}{ESCAPED}\t{}", file.opened_at, escape(&bytes)),
        };
        text
    })
}

/// `bytes` with `%` and everything but printable ASCII written as `%XX`.
pub(crate) fn escape(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| match byte {
            b'%' => "%25".to_owned(),
            b' '..=b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The bytes [`escape`] wrote as `text`. `None` when an escape is cut short or not hexadecimal.
pub(crate) fn unescape(text: &str) -> Option<Vec<u8>> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let hex = part.get(..2)?;
        bytes.push(u8::from_str_radix(hex, 16).ok()?);
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    Some(bytes)
}

/// Reads the text form. A line without a time and a path is skipped.
#[must_use]
pub fn from_text(text: &str, paths: PathBytes) -> Vec<OpenFile> {
    text.lines()
        .filter_map(|line| {
            let (opened, path) = line.split_once('\t')?;
            let opened = opened.trim();
            let (opened, bytes) = match opened.strip_suffix(ESCAPED) {
                Some(opened) => (opened, unescape(path)?),
                None => (opened, path.as_bytes().to_vec()),
            };
            let opened_at = opened.parse().ok()?;
            (!bytes.is_empty()).then(|| OpenFile {
                path: (paths.decode)(bytes),
                opened_at,
            })
        })
        .collect()
}

/// Reads the list saved at `path`. A file that does not exist yet gives an empty list.
///
/// # Errors
///
/// Fails when the file exists but cannot be read.
pub fn load(path: &Path, paths: PathBytes) -> Result<Vec<OpenFile>, CoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(from_text(&text, paths)),
        Err(source) if source.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(CoreError::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Writes `files` to `path`, creating its folder first if needed.
///
/// # Errors
///
/// Fails when the folder or the file cannot be written.
pub fn save(path: &Path, files: &[OpenFile], paths: PathBytes) -> Result<(), CoreError> {
    save::own_file(path, &to_text(files, paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTF8_PATHS: PathBytes = PathBytes {
        encode: |path| path.to_string_lossy().into_owned().into_bytes(),
        decode: |bytes| PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()),
    };

    #[test]
    fn a_name_with_a_line_break_reads_back() {
        let files = [file("/notes/50%\nhalf.md", 3), file("/notes/100%25.md", 4)];
        let text = to_text(&files, UTF8_PATHS);
        assert_eq!(text.lines().count(), 2);
        assert_eq!(from_text(&text, UTF8_PATHS), files);
    }

    #[test]
    fn a_broken_escape_is_skipped() {
        assert_eq!(from_text("1e\t/a%\n2e\t/b%zz\n", UTF8_PATHS), []);
    }

    fn file(path: &str, opened_at: u64) -> OpenFile {
        OpenFile {
            path: PathBuf::from(path),
            opened_at,
        }
    }

    #[test]
    fn the_text_form_reads_back_what_it_writes_in_order() {
        let files = [file("/notes/a.md", 100), file("/notes/b c.md", 200)];
        assert_eq!(from_text(&to_text(&files, UTF8_PATHS), UTF8_PATHS), files);
    }

    #[test]
    fn a_path_keeps_its_spaces_and_tabs() {
        let files = [file(" spaced\tname.md", 7)];
        assert_eq!(from_text(&to_text(&files, UTF8_PATHS), UTF8_PATHS), files);
    }

    #[test]
    fn damaged_lines_are_skipped() {
        let text = "100\t/a.md\nnot a time\t/b.md\n300\n\n400\t/d.md\n";
        assert_eq!(
            from_text(text, UTF8_PATHS),
            [file("/a.md", 100), file("/d.md", 400)]
        );
    }

    #[test]
    fn a_missing_file_loads_an_empty_list() {
        let path = std::env::temp_dir()
            .join(format!("nagira-open-files-{}-missing", std::process::id()))
            .join("open-files.txt");
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
        assert_eq!(load(&path, UTF8_PATHS).expect("loads"), Vec::new());
    }

    #[test]
    fn a_resolved_path_is_absolute_and_names_a_file_one_way() {
        assert!(resolve(Path::new("missing.md")).is_absolute());
        let dir = std::env::temp_dir().join(format!("nagira-resolve-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub")).expect("folder");
        fs::write(dir.join("a.md"), "a").expect("write");
        let direct = resolve(&dir.join("a.md"));
        assert_eq!(resolve(&dir.join("sub").join("..").join("a.md")), direct);
        assert!(!direct.to_string_lossy().starts_with(r"\\?\"));
        // A file that is gone has the name that it had.
        fs::remove_file(dir.join("a.md")).expect("it goes");
        assert_eq!(resolve(&dir.join("sub").join("..").join("a.md")), direct);
        if cfg!(windows) {
            let sub = resolve(&dir.join("sub"));
            assert_eq!(resolve(&dir.join("SUB").join("b.md")), sub.join("b.md"));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_verbatim_prefix_goes_from_drive_and_share_paths() {
        let plain = |path: &str| without_verbatim(PathBuf::from(path));
        assert_eq!(plain(r"\\?\C:\a.md"), PathBuf::from(r"C:\a.md"));
        assert_eq!(
            plain(r"\\?\UNC\host\share\a.md"),
            PathBuf::from(r"\\host\share\a.md")
        );
        assert_eq!(
            plain(r"\\?\Volume{1}\a.md"),
            PathBuf::from(r"\\?\Volume{1}\a.md")
        );
    }

    #[test]
    fn a_saved_list_loads_back() {
        let dir =
            std::env::temp_dir().join(format!("nagira-open-files-{}-saved", std::process::id()));
        let path = dir.join("open-files.txt");
        let files = [file("/a.md", 1)];
        save(&path, &files, UTF8_PATHS).expect("saves");
        assert_eq!(load(&path, UTF8_PATHS).expect("loads"), files);
        let _ = fs::remove_dir_all(&dir);
    }
}
