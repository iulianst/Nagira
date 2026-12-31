//! The list of open files and the document shown from it.

mod loads;

use std::path::{Path, PathBuf};

use crate::changes::watch_shown;
use crate::diagrams::codes_of;
use crate::dialog::{Dialog, Failure, Next};
use crate::document::Document;
use crate::edits;
use crate::io::Job;
use crate::links::open::{Followed, go_to_heading};
use crate::mode::Mode;
use crate::page::Page;
use crate::{FILE_MODES_FILE, OPEN_FILES_FILE, State, math, window_title};
use nagira_core::open_files::{self, OpenFile};
use nagira_core::{CoreError, Source};
use nagira_i18n::Message;
use nagira_render::{Item, reading_items};
use rune::{FileDialogOptions, Tx};

pub(crate) use loads::{LoadRequest, changes_page, loaded, read_again};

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
        // The save that follows was for the document that is replaced, and so was what the user let go.
        self.save_again = None;
        self.request.end_permission();
        self.doc = Some(Document::from_text(&loaded.text, loaded.has_bom));
        self.items = loaded.items;
        self.items_revision += 1;
        self.formulas.keep(math::of_items(&self.items));
        if self.mode == Mode::Read {
            self.diagrams.keep(codes_of(&self.items));
        }
        self.open_page();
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
        let mut earlier = self.doc.take();
        if let (Some(page), Some(earlier)) = (&self.page, &mut earlier) {
            earlier.set_caret(page.caret() as usize);
        }
        let last = self.page.take();
        let is_in_open = last.as_ref().is_some_and(Page::is_in_open);
        self.show_loaded(loaded);
        if let (Some(doc), Some(earlier)) = (self.doc.as_mut(), earlier) {
            doc.keep_caret(&earlier);
            self.open_page();
            self.on_page(|page, doc| {
                if is_in_open {
                    page.open_at_caret(doc.text());
                }
                page.leave_closed(doc.text());
                if let Some(last) = last {
                    page.find_last_part(doc.text(), &last, earlier.text());
                }
            });
        }
        if edits::drop_form(self)
            && let Some(page) = &mut self.page
        {
            page.take_focus();
        }
    }

    /// Makes `files[index]` the shown document if it can be read, and reports whether it was, for
    /// startup, before there is a window to keep responsive. A file that is gone is marked
    /// missing; the shown document stays as it was.
    pub(crate) fn show_index(&mut self, index: usize) -> bool {
        let Some(path) = self.files.get(index).map(|listed| listed.file.path.clone()) else {
            return false;
        };
        match load_file(&path) {
            Ok(loaded) => {
                self.files[index].missing = false;
                self.mode = self.file_modes.of(&path);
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

    /// Where the app's own file `name` is written. `None` without a config folder, and for a file that could not
    /// be read.
    pub(crate) fn own_file(&self, name: &str) -> Option<PathBuf> {
        let folder = self.config_dir.as_ref()?;
        (!self.unread.contains(&name)).then(|| folder.join(name))
    }

    /// Reports that the app's own file `name` could not be read, and leaves it as it is from now on.
    pub(crate) fn leave_unread(&mut self, name: &'static str, err: &CoreError) {
        self.unread.push(name);
        self.report(Message::OwnFilesFailed, err);
    }

    /// Saves the list of open files to the config folder, if there is one.
    pub(crate) fn save_open_files(&mut self) {
        let Some(path) = self.own_file(OPEN_FILES_FILE) else {
            return;
        };
        let files: Vec<OpenFile> = self
            .files
            .iter()
            .map(|listed| listed.file.clone())
            .collect();
        self.store(Job::List { path, files });
    }

    /// Remembers the mode of the shown file, for the next time it is opened.
    pub(crate) fn remember_mode(&mut self) {
        let Some(path) = self.shown_path().map(Path::to_path_buf) else {
            return;
        };
        self.file_modes.set(&path, self.mode);
        if let Some(path) = self.own_file(FILE_MODES_FILE) {
            let modes = self.file_modes.clone();
            self.store(Job::Modes { path, modes });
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
    Ok(parsed(&Source::load(path)?))
}

/// `source`, ready to show.
pub(crate) fn parsed(source: &Source) -> Loaded {
    let text = source.text().to_owned();
    let items = reading_items(&text);
    Loaded {
        text,
        has_bom: source.has_bom(),
        items,
    }
}

/// Asks for the one name that the file at `path` is listed by, and shows it. If a link is `followed`, it also asks what
/// is there. While a quit waits, nothing else is asked for.
pub(crate) fn look_up(s: &mut State, tx: &mut Tx, path: PathBuf, followed: Option<Followed>) {
    if edits::is_quitting(s) {
        return;
    }
    edits::supersede(s);
    let number = s.request.look_up();
    let job = Job::Resolve {
        path,
        number,
        followed,
    };
    s.submit(tx, job);
}

/// Opens the first file dropped on the window: it joins the list and is shown. A failed load
/// keeps the current document and title. The dropped file is only ever read.
pub(crate) fn drop_open(s: &mut State, files: &[PathBuf], tx: &mut rune::Tx) {
    if let Some(path) = files.first() {
        look_up(s, tx, path.clone(), None);
    }
}

/// Asks the OS for a file to open; the answer joins the list and is shown on a later frame.
pub(crate) fn open_file_dialog(s: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: s.localizer.text(Message::OpenFile),
        ..Default::default()
    };
    tx.open_file(options, |s: &mut State, result, tx| match result {
        Ok(Some(path)) => look_up(s, tx, path, None),
        Ok(None) => {}
        Err(err) => s.report(Message::OpenFailed, &err),
    });
}

/// Does `next`, which leaves no edits behind but those of the text at revision `let_go`.
pub(crate) fn run_next(s: &mut State, tx: &mut Tx, next: Next, let_go: Option<u64>) {
    match next {
        Next::Follow(path, followed) if is_shown(s, &path) => go_to_heading(s, tx, &followed),
        // The file that is shown already keeps its unsaved edits, so it is not read again.
        Next::Show(path) | Next::Open(path) if is_shown(s, &path) => {
            if let Some(page) = &mut s.page {
                page.forget_awaited_part();
            }
            tx.scroll_to_y("doc", 0.0);
        }
        Next::Show(path) if s.index_of(&path).is_none() => {}
        Next::Show(_) | Next::Open(_) | Next::Follow(..) => loads::read(s, tx, next, let_go),
        Next::Close(path) => match s.index_of(&path) {
            Some(index) => close_file(s, tx, index),
            // It was closed meanwhile, and a file can still wait.
            None => edits::go_on(s, tx),
        },
        Next::Quit => {
            // Quitting from here does not pass through the quit request, which flushes too.
            s.io.flush();
            tx.quit();
            #[cfg(test)]
            {
                s.request.has_quit = true;
            }
        }
    }
}

/// Whether the document of the file at `path` is shown.
pub(crate) fn is_shown(s: &State, path: &Path) -> bool {
    s.doc.is_some() && s.shown_path() == Some(path)
}

/// Lists `path`, if it is not listed, and shows it as the document, in the mode it was last shown in. Rune keeps the
/// scroll offset when the items change, so the caller has to scroll.
pub(crate) fn show_opened(s: &mut State, tx: &mut Tx, path: PathBuf, loaded: Loaded) {
    s.mode = s.file_modes.of(&path);
    let index = s.join(path);
    s.files[index].missing = false;
    // A prompt about the replaced document would now name this one.
    edits::end_question(s, tx);
    edits::drop_form(s);
    s.images.clear();
    s.formulas.clear();
    s.diagrams.clear();
    s.show_loaded(loaded);
    s.active = Some(index);
    s.mark_opened(index);
    watch_shown(s);
    tx.set_title(window_title(s));
}

/// Asks to show or close the listed file at `index`, through the unsaved-edits check.
pub(crate) fn leave_listed(s: &mut State, tx: &mut Tx, index: usize, next: fn(PathBuf) -> Next) {
    if let Some(listed) = s.files.get(index) {
        let path = listed.file.path.clone();
        edits::leave_or_run(s, tx, next(path));
    }
}

/// Closes `files[index]`. When it was the shown document, the file that is on its way takes its place, or else a
/// neighbour; with the last file closed the document area empties and the title drops back to the app name.
pub(crate) fn close_file(s: &mut State, tx: &mut Tx, index: usize) {
    if index >= s.files.len() {
        return;
    }
    let was_active = s.active == Some(index);
    let is_page_awaited = s.request.awaits_file();
    let closed = s.files.remove(index).file.path;
    s.request.forget(&closed);
    edits::forget(s, &closed);
    s.save_open_files();
    if was_active {
        s.active = None;
        s.doc = None;
        s.page = None;
        s.items.clear();
        s.images.clear();
        s.formulas.clear();
        s.diagrams.clear();
        s.request.take_reading_again();
        edits::end_question(s, tx);
        watch_shown(s);
        tx.set_title(window_title(s));
        tx.scroll_to_y("doc", 0.0);
    } else if let Some(a) = s.active {
        // Closing a file before the shown one shifts its index left; later ones are unchanged.
        if index < a {
            s.active = Some(a - 1);
        }
    }
    // A file that was to be shown on the empty page can be the closed one too.
    let is_left_empty = s.active.is_none() && (was_active || is_page_awaited);
    if is_left_empty && !s.request.has_file() {
        let neighbour = s.files.get(index).or(s.files.last());
        if let Some(path) = neighbour.map(|listed| listed.file.path.clone()) {
            loads::show_stand_in(s, tx, path);
        }
    }
    edits::go_on(s, tx);
}

/// The file name the panel shows for `path`.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
