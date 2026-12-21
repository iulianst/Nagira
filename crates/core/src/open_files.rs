//! The files the app had open, kept so they reopen at the next start. One line per file: the time
//! it was opened, in seconds since the Unix epoch, a tab, then the path. A damaged line is skipped.
//! Nothing here checks that a file still exists: a file that is gone stays in the list.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::CoreError;

/// A file the app had open: its path and when it was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFile {
    pub path: PathBuf,
    /// Seconds since the Unix epoch.
    pub opened_at: u64,
}

/// The text form: one line per file, in list order.
#[must_use]
pub fn to_text(files: &[OpenFile]) -> String {
    use std::fmt::Write;
    files.iter().fold(String::new(), |mut text, file| {
        writeln!(text, "{}\t{}", file.opened_at, file.path.to_string_lossy())
            .expect("a String accepts every write");
        text
    })
}

/// Reads the text form. A line without a time and a path is skipped.
#[must_use]
pub fn from_text(text: &str) -> Vec<OpenFile> {
    text.lines()
        .filter_map(|line| {
            let (opened, path) = line.split_once('\t')?;
            let opened_at = opened.trim().parse().ok()?;
            (!path.is_empty()).then(|| OpenFile {
                path: PathBuf::from(path),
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
pub fn load(path: &Path) -> Result<Vec<OpenFile>, CoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(from_text(&text)),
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
pub fn save(path: &Path, files: &[OpenFile]) -> Result<(), CoreError> {
    let write = || -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, to_text(files))
    };
    write().map_err(|source| CoreError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, opened_at: u64) -> OpenFile {
        OpenFile {
            path: PathBuf::from(path),
            opened_at,
        }
    }

    #[test]
    fn the_text_form_reads_back_what_it_writes_in_order() {
        let files = [file("/notes/a.md", 100), file("/notes/b c.md", 200)];
        assert_eq!(from_text(&to_text(&files)), files);
    }

    #[test]
    fn a_path_keeps_its_spaces_and_tabs() {
        let files = [file(" spaced\tname.md", 7)];
        assert_eq!(from_text(&to_text(&files)), files);
    }

    #[test]
    fn damaged_lines_are_skipped() {
        let text = "100\t/a.md\nnot a time\t/b.md\n300\n\n400\t/d.md\n";
        assert_eq!(from_text(text), [file("/a.md", 100), file("/d.md", 400)]);
    }

    #[test]
    fn a_missing_file_loads_an_empty_list() {
        let path = std::env::temp_dir()
            .join(format!("nagira-open-files-{}-missing", std::process::id()))
            .join("open-files.txt");
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
        assert_eq!(load(&path).expect("loads"), Vec::new());
    }

    #[test]
    fn a_saved_list_loads_back() {
        let dir =
            std::env::temp_dir().join(format!("nagira-open-files-{}-saved", std::process::id()));
        let path = dir.join("open-files.txt");
        let files = [file("/a.md", 1)];
        save(&path, &files).expect("saves");
        assert_eq!(load(&path).expect("loads"), files);
        let _ = fs::remove_dir_all(&dir);
    }
}
