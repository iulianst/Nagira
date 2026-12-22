//! The list of open files and the document shown from it.

use std::path::{Path, PathBuf};

use crate::changes::watch_shown;
use crate::dialog::{Dialog, Failure, Next};
use crate::document::Document;
use crate::edits;
use crate::{OPEN_FILES_FILE, PATHS, State, window_title};
use nagira_core::open_files::{self, OpenFile};
use nagira_core::{CoreError, Source};
use nagira_i18n::Message;
use nagira_markdown::parse;
use nagira_render::Item;
use rune::{FileDialogOptions, Tx};

/// A file in the list: what it is, and whether it was last found missing. A missing file stays in
/// the list, struck through, until it is found again or closed.
#[derive(Clone, Debug)]
pub(crate) struct Listed {
    pub(crate) file: OpenFile,
    pub(crate) missing: bool,
}

impl State {
    /// Lists a file saved last time. It is marked missing when it is no longer there. A file
    /// listed already is left as it is.
    pub(crate) fn restore(&mut self, mut file: OpenFile) {
        // Lists saved by earlier versions hold paths as they were typed. A file that is gone
        // keeps its path: nothing tells which folder a relative one meant.
        if file.path.exists() {
            file.path = open_files::resolve(&file.path);
        }
        if self
            .files
            .iter()
            .any(|listed| listed.file.path == file.path)
        {
            return;
        }
        let missing = !file.path.exists();
        self.files.push(Listed { file, missing });
    }

    /// Records that `files[index]` was opened just now, after every other file in the list, and
    /// saves the list. The next start shows the latest.
    pub(crate) fn mark_opened(&mut self, index: usize) {
        let newest = self.files.iter().map(|listed| listed.file.opened_at).max();
        if let Some(listed) = self.files.get_mut(index) {
            listed.file.opened_at = now_secs().max(newest.map_or(0, |at| at.saturating_add(1)));
        }
        self.save_open_files();
    }

    /// Lists `path` opened now, unless it is listed already. Returns its index in the list.
    pub(crate) fn join(&mut self, path: PathBuf) -> usize {
        if let Some(index) = self
            .files
            .iter()
            .position(|listed| listed.file.path == path)
        {
            return index;
        }
        let file = OpenFile {
            path,
            opened_at: now_secs(),
        };
        self.files.push(Listed {
            file,
            missing: false,
        });
        self.files.len() - 1
    }

    /// The index in the list of the file at `path`, if it is listed.
    pub(crate) fn index_of(&self, path: &Path) -> Option<usize> {
        self.files
            .iter()
            .position(|listed| listed.file.path == path)
    }

    /// Makes `loaded` the shown document, with its display items.
    pub(crate) fn show_loaded(&mut self, loaded: Loaded) {
        self.doc = Some(Document::from_text(&loaded.text, loaded.has_bom));
        self.items = loaded.items;
        self.items_revision += 1;
    }

    /// Shows that `what` could not be done. A dialog that is open, an earlier failure included,
    /// comes back afterwards. A failure already on screen is not stacked again.
    pub(crate) fn report(&mut self, what: Message, detail: &dyn std::fmt::Display) {
        tracing::warn!("{}: {detail}", what.id());
        let detail = detail.to_string();
        if let Some(Dialog::Error(shown)) = &self.dialog
            && shown.what == what
            && shown.detail == detail
        {
            return;
        }
        let then = self.dialog.take().map(Box::new);
        self.dialog = Some(Dialog::Error(Failure { what, detail, then }));
    }

    /// Replaces the shown document with a newer reading of the same file, keeping the caret.
    pub(crate) fn reload_shown(&mut self, loaded: Loaded) {
        let earlier = self.doc.take();
        self.show_loaded(loaded);
        if let (Some(doc), Some(earlier)) = (self.doc.as_mut(), earlier) {
            doc.keep_caret(&earlier);
        }
    }

    /// Makes `files[index]` the shown document if it can be read, and reports whether it was. A
    /// file that is gone is marked missing; the shown document stays as it was.
    pub(crate) fn show_index(&mut self, index: usize) -> bool {
        let Some(path) = self.files.get(index).map(|listed| listed.file.path.clone()) else {
            return false;
        };
        match load_file(&path) {
            Ok(loaded) => {
                self.files[index].missing = false;
                self.show_loaded(loaded);
                self.active = Some(index);
                true
            }
            Err(_) if !path.exists() => {
                self.files[index].missing = true;
                false
            }
            Err(err) => {
                self.report(Message::OpenFailed, &err);
                false
            }
        }
    }

    /// Saves the list of open files to the config folder, if there is one.
    pub(crate) fn save_open_files(&mut self) {
        let Some(dir) = &self.config_dir else {
            return;
        };
        if self.keep_list_file {
            return;
        }
        let files: Vec<OpenFile> = self
            .files
            .iter()
            .map(|listed| listed.file.clone())
            .collect();
        if let Err(err) = open_files::save(&dir.join(OPEN_FILES_FILE), &files, PATHS) {
            self.report(Message::OwnFilesFailed, &err);
        }
    }
}

/// The seconds since the Unix epoch, now. Zero if the clock is before the epoch.
pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// A file read for display: its text without the BOM, whether it had a BOM, and the display items
/// of the text.
#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) text: String,
    pub(crate) has_bom: bool,
    pub(crate) items: Vec<Item>,
}

/// Reads `path` as a Markdown document. Loading never writes the file.
pub(crate) fn load_file(path: &Path) -> Result<Loaded, CoreError> {
    let source = Source::load(path)?;
    let text = source.text().to_owned();
    let items = nagira_render::items(&parse(&text));
    Ok(Loaded {
        text,
        has_bom: source.has_bom(),
        items,
    })
}

/// Opens the first file dropped on the window: it joins the list and is shown. A failed load
/// keeps the current document and title. The dropped file is only ever read.
pub(crate) fn drop_open(s: &mut State, files: &[PathBuf], tx: &mut rune::Tx) {
    if let Some(path) = files.first() {
        edits::leave_or_run(s, tx, Next::Open(open_files::resolve(path)));
    }
}

/// Asks the OS for a file to open; the answer joins the list and is shown on a later frame.
pub(crate) fn open_file_dialog(s: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: s.localizer.text(Message::OpenFile),
        ..Default::default()
    };
    tx.open_file(options, |s: &mut State, result, tx| match result {
        Ok(Some(path)) => edits::leave_or_run(s, tx, Next::Open(open_files::resolve(&path))),
        Ok(None) => {}
        Err(err) => s.report(Message::OpenFailed, &err),
    });
}

/// Does a leave the user asked for, once it is clear to go ahead.
pub(crate) fn run_next(s: &mut State, tx: &mut Tx, next: Next) {
    match next {
        Next::Show(path) => {
            if let Some(index) = s.index_of(&path) {
                show_file(s, tx, index);
            }
        }
        Next::Close(path) => {
            if let Some(index) = s.index_of(&path) {
                close_file(s, tx, index);
            }
        }
        Next::Open(path) => open_path(s, tx, path),
        Next::Quit => tx.quit(),
    }
}

/// Adds `path` to the list, or activates it when it is already listed, and shows it. A failed load
/// leaves the list and the shown document untouched.
pub(crate) fn open_path(s: &mut State, tx: &mut Tx, path: PathBuf) {
    if s.files.iter().any(|listed| listed.file.path == path) {
        let index = s.join(path);
        show_file(s, tx, index);
        return;
    }
    match load_file(&path) {
        Ok(loaded) => {
            let index = s.join(path);
            s.show_loaded(loaded);
            s.active = Some(index);
            s.mark_opened(index);
            watch_shown(s);
            // Rune keeps the scroll offset when the items change; a newly shown document starts
            // at its top, as one opened from the command line does.
            tx.scroll_to_y("doc", 0.0);
            tx.set_title(window_title(s));
        }
        Err(err) => s.report(Message::OpenFailed, &err),
    }
}

/// Asks to show or close the listed file at `index`, through the unsaved-edits check.
pub(crate) fn leave_listed(s: &mut State, tx: &mut Tx, index: usize, next: fn(PathBuf) -> Next) {
    if let Some(listed) = s.files.get(index) {
        let path = listed.file.path.clone();
        edits::leave_or_run(s, tx, next(path));
    }
}

/// Shows `files[index]` as the document, scrolled to its top, and names the window. The file that
/// is shown already keeps its unsaved edits, so it is not read again.
pub(crate) fn show_file(s: &mut State, tx: &mut Tx, index: usize) {
    if s.active == Some(index) && s.doc.is_some() {
        tx.scroll_to_y("doc", 0.0);
        return;
    }
    if s.show_index(index) {
        s.mark_opened(index);
        watch_shown(s);
        tx.scroll_to_y("doc", 0.0);
        tx.set_title(window_title(s));
    }
}

/// Closes `files[index]`. When it was the shown document, a neighbour takes its place; with the
/// last file closed the document area empties and the title drops back to the app name.
pub(crate) fn close_file(s: &mut State, tx: &mut Tx, index: usize) {
    if index >= s.files.len() {
        return;
    }
    let was_active = s.active == Some(index);
    s.files.remove(index);
    s.save_open_files();
    if s.files.is_empty() {
        s.active = None;
        watch_shown(s);
        s.doc = None;
        s.items.clear();
        tx.set_title(window_title(s));
        tx.scroll_to_y("doc", 0.0);
        return;
    }
    if was_active {
        s.active = None;
        let next = index.min(s.files.len() - 1);
        show_file(s, tx, next);
        if s.active.is_none() {
            s.doc = None;
            s.items.clear();
            watch_shown(s);
            tx.set_title(window_title(s));
        }
    } else if let Some(a) = s.active {
        // Closing a file before the shown one shifts its index left; later ones are unchanged.
        if index < a {
            s.active = Some(a - 1);
        }
    }
}

/// The file name the panel shows for `path`.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
