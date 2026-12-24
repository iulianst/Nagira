//! The mode each file was last shown in, kept so it opens in that one again, also after it was closed.
//! One line per file: the name of the mode, a tab, then the path, percent-escaped. A damaged line is
//! skipped. A file shown in Read has no line, since that is what a new file gets.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::open_files::{PathBytes, escape, unescape};
use crate::{CoreError, save};

/// How many files are remembered. The ones changed longest ago go first.
const REMEMBERED: usize = 500;

/// How a document is presented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The rendered page, read only.
    #[default]
    Read,
    /// The Markdown source, edited as text.
    Source,
    /// The rendered page, edited in place.
    Edit,
}

impl Mode {
    /// Every mode.
    pub const ALL: [Self; 3] = [Self::Read, Self::Source, Self::Edit];

    const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Source => "source",
            Self::Edit => "edit",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }
}

/// The files last shown in another mode than Read, the latest change at the end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileModes(Vec<(PathBuf, Mode)>);

impl FileModes {
    /// The mode `path` was last shown in. A file not seen before has Read.
    #[must_use]
    pub fn of(&self, path: &Path) -> Mode {
        let found = self.0.iter().find(|(known, _)| known == path);
        found.map_or(Mode::Read, |(_, mode)| *mode)
    }

    /// Remembers that `path` is shown in `mode`.
    pub fn set(&mut self, path: &Path, mode: Mode) {
        self.0.retain(|(known, _)| known != path);
        if mode != Mode::Read {
            self.0.push((path.to_path_buf(), mode));
        }
        let extra = self.0.len().saturating_sub(REMEMBERED);
        self.0.drain(..extra);
    }

    /// The text form.
    #[must_use]
    pub fn to_text(&self, paths: PathBytes) -> String {
        let line = |(path, mode): &(PathBuf, Mode)| {
            format!("{}\t{}\n", mode.name(), escape(&(paths.encode)(path)))
        };
        self.0.iter().map(line).collect()
    }

    /// Reads the text form.
    #[must_use]
    pub fn from_text(text: &str, paths: PathBytes) -> Self {
        let mut modes = Self::default();
        for line in text.lines() {
            let parts = line.split_once('\t').and_then(|(name, path)| {
                let bytes = unescape(path).filter(|bytes| !bytes.is_empty())?;
                Some((Mode::from_name(name)?, (paths.decode)(bytes)))
            });
            if let Some((mode, path)) = parts {
                modes.set(&path, mode);
            }
        }
        modes
    }
}

/// Reads the modes saved at `path`. A file that does not exist yet gives none.
///
/// # Errors
///
/// Fails when the file exists but cannot be read.
pub fn load(path: &Path, paths: PathBytes) -> Result<FileModes, CoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(FileModes::from_text(&text, paths)),
        Err(source) if source.kind() == ErrorKind::NotFound => Ok(FileModes::default()),
        Err(source) => Err(CoreError::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Writes `modes` to `path`, creating its folder first if needed.
///
/// # Errors
///
/// Fails when the folder or the file cannot be written.
pub fn save(path: &Path, modes: &FileModes, paths: PathBytes) -> Result<(), CoreError> {
    save::own_file(path, &modes.to_text(paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTF8_PATHS: PathBytes = PathBytes {
        encode: |path| path.to_string_lossy().into_owned().into_bytes(),
        decode: |bytes| PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()),
    };

    #[test]
    fn a_file_not_seen_before_is_read() {
        let mut modes = FileModes::default();
        assert_eq!(modes.of(Path::new("/a.md")), Mode::Read);
        modes.set(Path::new("/a.md"), Mode::Edit);
        assert_eq!(modes.of(Path::new("/a.md")), Mode::Edit);
        assert_eq!(modes.of(Path::new("/b.md")), Mode::Read);
        modes.set(Path::new("/a.md"), Mode::Read);
        assert_eq!(modes, FileModes::default(), "Read takes no line");
    }

    #[test]
    fn the_text_form_reads_back() {
        let mut modes = FileModes::default();
        modes.set(Path::new("/a b.md"), Mode::Edit);
        modes.set(Path::new("/é\t50%\n.md"), Mode::Source);
        let text = modes.to_text(UTF8_PATHS);
        assert_eq!(text.lines().count(), 2);
        assert_eq!(FileModes::from_text(&text, UTF8_PATHS), modes);
    }

    #[test]
    fn damaged_lines_are_skipped() {
        let text = "edit\t/a.md\nwrite\t/b.md\nedit\nsource\t\nsource\t/%z.md\nsource\t/c.md\n";
        let modes = FileModes::from_text(text, UTF8_PATHS);
        assert_eq!(modes.to_text(UTF8_PATHS), "edit\t/a.md\nsource\t/c.md\n");
    }

    #[test]
    fn the_oldest_changes_are_forgotten() {
        let path = |index: usize| PathBuf::from(format!("/{index}.md"));
        let mut modes = FileModes::default();
        for index in 0..REMEMBERED {
            modes.set(&path(index), Mode::Edit);
        }
        modes.set(&path(0), Mode::Source);
        modes.set(&path(REMEMBERED), Mode::Edit);
        assert_eq!(modes.of(&path(0)), Mode::Source, "changed lately");
        assert_eq!(modes.of(&path(1)), Mode::Read, "forgotten");
        assert_eq!(modes.of(&path(2)), Mode::Edit);
    }

    #[test]
    fn saved_modes_load_back() {
        let dir = std::env::temp_dir().join(format!("nagira-file-modes-{}", std::process::id()));
        let path = dir.join("file-modes.txt");
        assert_eq!(
            load(&path, UTF8_PATHS).expect("no file yet"),
            FileModes::default()
        );
        let mut modes = FileModes::default();
        modes.set(Path::new("/a.md"), Mode::Edit);
        save(&path, &modes, UTF8_PATHS).expect("saves");
        assert_eq!(load(&path, UTF8_PATHS).expect("loads"), modes);
        let _ = fs::remove_dir_all(&dir);
    }
}
