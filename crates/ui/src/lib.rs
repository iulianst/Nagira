//! Nagira UI: the thin view layer over Rune, and the only crate that touches Rune.
//!
//! Paints the framework-free display items ([`nagira_render::Item`]) with Rune's light or dark theme following the
//! system setting. Most items are one text element or a rule; a code block is a bordered card, a table is a grid of
//! aligned cells, and a Mermaid diagram is drawn. The scrolling viewport lays them out, Ctrl + mouse wheel zooms the
//! text in small steps, and dropping a file onto the window opens it, replacing the current document. The shown file
//! reloads when it changes on disk. The text can be selected and copied with the mouse, Ctrl+A and Ctrl+C, or the
//! right-click menu. A click on a link opens the browser, the mail program or another Markdown file, or goes to a
//! heading. The document's mode, chosen in its toolbar, is Read or Source Edit; Source Edit edits the Markdown text and
//! Ctrl+S saves it, with unsaved edits asked about before the file is left.

#![forbid(unsafe_code)]

mod changes;
mod colors;
mod commands;
mod composing;
mod copied;
mod diagrams;
mod dialog;
mod document;
mod edits;
mod files;
mod form;
mod icons;
mod images;
mod io;
mod language;
mod links;
mod math;
#[cfg(feature = "measure")]
pub mod measure;
mod mode;
mod page;
mod picker;
mod popup;
mod preferences;
mod request;
mod settled;
mod source;
mod style;
mod tasks;
mod undo;
mod view;
mod watch;
mod worker;
mod zoom;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use colors::Colors;
use copied::Copied;
use diagrams::{Diagrams, codes_of};
use dialog::Dialog;
use document::Document;
use files::{Listed, Loaded, file_name, load_file, run_next};
use images::Images;
use io::{Inbox, Io};
use math::Formulas;
use mode::Mode;
use nagira_core::file_modes::{self, FileModes};
use nagira_core::open_files::{self, PathBytes};
use nagira_core::save::Replacer;
use nagira_core::settings::{self, Settings};
use nagira_i18n::{Localizer, Message};
use nagira_render::{Item, reading_items};
use page::Page;
use preferences::use_language;
use request::Request;
use rune::{KeyEvent, Live, PopupMenuRequest, Tx};
use style::{CHOICE_GAP, choice, code_font, scrim, selection_fill};
use watch::Watch;

pub use changes::{poll, setup};
pub use edits::quit_request;
pub use popup::open_menu;
pub use settled::is_settled;
pub use view::view;

/// The settings file, in the config folder.
const SETTINGS_FILE: &str = "settings.txt";

/// The list of open files, in the config folder.
const OPEN_FILES_FILE: &str = "open-files.txt";

/// The mode each file was last shown in, in the config folder.
const FILE_MODES_FILE: &str = "file-modes.txt";

/// How a saved document takes the old file's place on this system.
const FILES: Replacer = Replacer {
    carry_over: nagira_platform::carry_over,
    rename_over: nagira_platform::rename_over,
};

/// How the files of the app store paths.
const PATHS: PathBytes = PathBytes {
    encode: nagira_platform::path_bytes,
    decode: nagira_platform::path_from_bytes,
};

/// What a phone app has that a desktop does not.
#[derive(Clone, Debug, Default)]
struct Phone {
    /// The name of the picked document being shown, or `None` before one is picked.
    picked: Option<String>,
}

/// The view state: the list of open files, the document being shown, and the text zoom.
#[derive(Debug)]
pub struct State {
    /// The display items of the shown document, in document order, as the rendered page shows them.
    pub items: Vec<Item>,
    /// Counts the replacements of `items`. The rendered rows carry it in their keys, so a new
    /// document is measured afresh instead of reusing the heights of the one before.
    items_revision: u64,
    /// The images of the shown document.
    images: Images,
    /// The formulas of the shown document.
    formulas: Formulas,
    /// The diagrams of the shown document.
    diagrams: Diagrams,
    /// The colors of the code on the page.
    colors: Colors,
    /// The code that was copied last.
    copied: Copied,
    /// Counts the pages of Edit mode, whose rows carry it in their keys for the same reason.
    page_count: u64,
    /// The shown document's text as the editor holds it, with its unsaved edits. `None` when nothing
    /// is open.
    doc: Option<Document>,
    /// How the shown document is presented.
    mode: Mode,
    /// The mode each file was last shown in.
    file_modes: FileModes,
    /// The page of Edit mode, while the document is shown in it.
    page: Option<Page>,
    /// What waits until the text being composed is written.
    waiting: composing::Waiting,
    /// The open files, in list order. The panel lists them; the shown document is `files[active]`.
    files: Vec<Listed>,
    /// The index into `files` of the document being shown, or `None` when nothing is open.
    active: Option<usize>,
    /// Whether the left panel is shown.
    panel_open: bool,
    /// Watches the shown file for changes on disk. Started by [`setup`]; `None` until then.
    watch: Option<Watch>,
    /// Text zoom in whole steps of [`FONT_ZOOM_STEP`]; 0 is the default size.
    font_steps: i32,
    /// Wheel notches not yet enough for a whole font step.
    pending_notches: f32,
    /// Vertical scroll offset of the document viewport, in content points. Tracked so a zoom can
    /// keep the viewport center anchored.
    scroll_y: f32,
    /// Height of the document viewport, in points.
    viewport_h: f32,
    /// The largest scroll offset of the document, in content points; 0 when it fits.
    scroll_max_y: f32,
    /// Where the scroll thumb starts in its track, in points. Live, so a scroll moves the thumb
    /// without rebuilding the view.
    thumb_top: Arc<Live<f32>>,
    /// How long the scroll thumb is, in points; 0 when the document fits, so nothing is drawn.
    thumb_len: Arc<Live<f32>>,
    /// The scroll offset when a drag of the thumb began.
    grab_scroll: f32,
    /// When the last click on a link was, or the one that ended a dialog, or when a question went by itself, or the last
    /// quick click right after it, on the clock of Rune in seconds.
    link_click: Option<f64>,
    /// When an item was last picked from a menu or an address was opened, until a button of the mouse or a finger goes
    /// down.
    rest_from: Option<SystemTime>,
    /// When a question last went by itself, on the same clock.
    question_end: Option<f64>,
    /// The last time a button of the mouse or a finger went down in Read mode or a dialog.
    last_press: links::Press,
    /// The links that the mouse and the keyboard are on.
    pointed: links::shown::Pointed,
    /// The dialog shown over the window, if any.
    dialog: Option<Dialog>,
    /// The theme and accent the user chose.
    settings: Settings,
    /// The app's config folder, where the settings and the open files are saved. `None` when the
    /// platform has none, so choices last only for this run.
    config_dir: Option<PathBuf>,
    /// The language of the app's text: the one picked in the settings, else the system's.
    localizer: Arc<Localizer>,
    /// The system's language tag, read at startup. `None` when the system reports none.
    system_tag: Option<String>,
    /// The files of the app that could not be read at startup, so they are not written over.
    unread: Vec<&'static str>,
    /// Where file work is done. On other threads after [`setup`].
    io: Io,
    /// What the file worker has found, waiting for the UI thread to apply it.
    done: Inbox,
    /// What the user asked for last and has not got yet.
    request: Request,
    /// The text when another save was asked for while one was under way, which it follows.
    save_again: Option<String>,
    /// Set on a phone: files are opened with the system's picker, and there is no file panel.
    phone: Option<Phone>,
    /// The last pop-up menu Rune asked the window to draw, on a system without native ones.
    popup: Option<PopupMenuRequest>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            items_revision: 0,
            images: Images::default(),
            formulas: Formulas::default(),
            diagrams: Diagrams::default(),
            colors: Colors::default(),
            copied: Copied::default(),
            page_count: 0,
            doc: None,
            mode: Mode::default(),
            file_modes: FileModes::default(),
            page: None,
            waiting: composing::Waiting::default(),
            files: Vec::new(),
            active: None,
            panel_open: true,
            watch: None,
            font_steps: 0,
            pending_notches: 0.0,
            scroll_y: 0.0,
            viewport_h: 0.0,
            scroll_max_y: 0.0,
            thumb_top: Arc::new(Live::new(0.0)),
            thumb_len: Arc::new(Live::new(0.0)),
            grab_scroll: 0.0,
            link_click: None,
            rest_from: None,
            question_end: None,
            last_press: links::Press::default(),
            pointed: links::shown::Pointed::default(),
            dialog: None,
            settings: Settings::default(),
            config_dir: None,
            localizer: Arc::new(Localizer::for_locale(None)),
            system_tag: None,
            unread: Vec::new(),
            io: Io::default(),
            done: Inbox::default(),
            request: Request::default(),
            save_again: None,
            phone: None,
            popup: None,
        }
    }
}

/// The window title: the app name, plus the shown file's path when there is one.
pub fn window_title(s: &State) -> String {
    match s.shown_path() {
        Some(path) => s.localizer.text_with(
            Message::WindowTitle,
            &[("path", &path.display().to_string())],
        ),
        None => "Nagira".to_string(),
    }
}

/// Restores the app at startup. The files saved last time come back into the list, each marked
/// missing if it is no longer there. `path`, the file on the command line, joins the list and is
/// shown. Without it, the most recently opened file that still exists is shown. The saved settings
/// are loaded from `config_dir`, and the list is saved back there when `path` joins it. Reading
/// only: no file on disk is written. The app's text is in the language the settings pick, or else
/// `system_tag`, the system's language. That language also names Rune's own menu items.
///
/// Never fails: a file that cannot be read is shown as a failure over the window, and settings or
/// a file list that cannot be read are left on disk as they are.
#[must_use]
pub fn startup(path: Option<&Path>, config_dir: Option<&Path>, system_tag: Option<&str>) -> State {
    let mut s = State {
        config_dir: config_dir.map(Path::to_path_buf),
        system_tag: system_tag.map(str::to_owned),
        ..State::default()
    };
    if let Some(dir) = config_dir {
        match settings::load(&dir.join(SETTINGS_FILE)) {
            Ok(saved) => s.settings = saved,
            Err(err) => s.leave_unread(SETTINGS_FILE, &err),
        }
        match open_files::load(&dir.join(OPEN_FILES_FILE), PATHS) {
            Ok(saved) => {
                for file in saved {
                    s.restore(file);
                }
            }
            Err(err) => s.leave_unread(OPEN_FILES_FILE, &err),
        }
        match file_modes::load(&dir.join(FILE_MODES_FILE), PATHS) {
            Ok(saved) => s.file_modes = saved,
            Err(err) => s.leave_unread(FILE_MODES_FILE, &err),
        }
    }
    use_language(&mut s);
    if let Some(path) = path {
        let path = open_files::resolve(path);
        match load_file(&path) {
            Ok(loaded) => {
                s.mode = s.file_modes.of(&path);
                let index = s.join(path);
                s.files[index].missing = false;
                s.active = Some(index);
                s.show_loaded(loaded);
                s.mark_opened(index);
            }
            Err(err) => s.report(Message::OpenFailed, &err),
        }
    } else {
        let newest = s
            .files
            .iter()
            .enumerate()
            .filter(|(_, listed)| !listed.missing)
            .max_by_key(|(_, listed)| listed.file.opened_at)
            .map(|(index, _)| index);
        if let Some(index) = newest {
            s.show_index(index);
        }
    }
    s
}

impl State {
    /// The start of a phone app: a read-only view of `markdown`, which is not a file, with the
    /// system's document picker to open others. The app's text is in `system_tag`'s language.
    /// Nothing is saved.
    #[must_use]
    pub fn preview(markdown: &str, system_tag: Option<&str>) -> Self {
        let mut s = Self {
            panel_open: false,
            phone: Some(Phone::default()),
            system_tag: system_tag.map(str::to_owned),
            ..Self::new(reading_items(markdown))
        };
        use_language(&mut s);
        s
    }
}

impl State {
    /// Builds the page of Edit mode from the shown document, with the caret where the document has it.
    fn open_page(&mut self) {
        let doc = self.doc.as_ref().filter(|_| self.mode == Mode::Edit);
        self.page_count += 1;
        self.page = doc.map(|doc| {
            let mut page = Page::new(doc.text(), doc.edit.range().1 as u32);
            if doc.edit.anchor != doc.edit.focus {
                page.select_source(doc.text(), doc.edit.anchor, doc.edit.focus);
            }
            page.take_focus();
            page
        });
        self.keep_diagrams();
        self.take_drawings();
    }

    /// Lets go of the diagrams that the page does not have any more.
    fn keep_diagrams(&mut self) {
        if let (Some(page), Some(doc)) = (&self.page, &self.doc) {
            let codes = page.diagram_codes(doc.text());
            self.diagrams.keep(codes.iter().map(String::as_str));
        }
    }
}

/// Shows or hides the left panel.
fn toggle_panel(s: &mut State) {
    s.panel_open = !s.panel_open;
}

fn open_settings(s: &mut State) {
    s.dialog = Some(Dialog::Settings);
}

/// Closes the dialog over the window, keeping any unsaved edits. A failure gives way to the dialog
/// it covered.
fn close_dialog(s: &mut State) {
    s.dialog = match s.dialog.take() {
        Some(Dialog::Error(failure)) => failure.then.map(|then| *then),
        Some(Dialog::Form(_)) => {
            if let Some(page) = &mut s.page {
                page.take_focus();
            }
            None
        }
        _ => None,
    };
}

/// Chooses a document mode, unless it cannot be chosen yet.
fn set_mode(s: &mut State, tx: &mut Tx, mode: Mode) {
    if mode::is_available(mode) && mode != s.mode {
        s.when_written(tx, move |s, tx| show_mode(s, tx, mode));
    }
}

/// Goes to a mode. Read gets the edits of the others: its page is built again from the text. The caret
/// goes with the document from one kind of editing to the other.
fn show_mode(s: &mut State, tx: &mut Tx, mode: Mode) {
    s.diagrams.drop_waiting();
    let page = s.page.take();
    // No formula is open any more. Else the page of Read mode would show the last drawing of one that cannot be drawn.
    s.formulas.follow(None);
    if let Some(doc) = &mut s.doc {
        if let Some(page) = page {
            let selected = page.ends();
            doc.set_selection(selected.anchor as usize, selected.caret as usize);
        }
        doc.end_run();
    }
    s.formulas.drop_waiting();
    if mode == Mode::Read
        && let Some(doc) = &s.doc
    {
        s.items = reading_items(doc.text());
        s.items_revision += 1;
        s.formulas.keep(math::of_items(&s.items));
        s.diagrams.keep(codes_of(&s.items));
    }
    s.mode = mode;
    s.remember_mode();
    match mode {
        Mode::Read => {}
        Mode::Source => tx.focus(source::EDITOR_KEY, false),
        Mode::Edit => {
            s.open_page();
            s.on_page(|page, doc| page.leave_closed(doc.text()));
            s.reveal_page_caret(tx);
        }
    }
}

impl State {
    /// Goes to Source Edit, with the caret at byte `at`.
    pub(crate) fn show_source_at(&mut self, at: u32, tx: &mut Tx) {
        show_mode(self, tx, Mode::Source);
        if let Some(doc) = &mut self.doc {
            doc.set_selection(at as usize, at as usize);
        }
    }
}

/// Handles the window's shortcuts before any focused element sees the key: Ctrl+S saves the shown
/// document, and the mode shortcuts choose a mode. A dialog or a menu open over the window takes the
/// keys instead. A key that was meant for a question that has just gone does nothing.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if links::is_for_question(s, tx) {
        return true;
    }
    if s.dialog.is_some() || popup::open_request(s).is_some() {
        return false;
    }
    if s.mode == Mode::Source && source::editor_key(s, ev, tx) {
        return true;
    }
    if edits::is_save_key(ev, tx) {
        edits::save(s, tx);
        return true;
    }
    if !undo::has_focus(s, tx) && (undo::take_key(s, ev, tx) || commands::take_key(s, ev, tx)) {
        return true;
    }
    match mode::from_key(ev, tx) {
        Some(mode) => {
            set_mode(s, tx, mode);
            true
        }
        None => false,
    }
}

/// The documents that the tests of the Markdown crate use too.
#[cfg(test)]
#[path = "../../markdown/tests/common/mod.rs"]
mod documents;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod edit_tests;

#[cfg(test)]
mod io_tests;
