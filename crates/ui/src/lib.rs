//! Nagira UI: the thin view layer over Rune, and the only crate that touches Rune.
//!
//! Paints the framework-free display items ([`nagira_render::Item`]) with Rune's light or dark
//! theme following the system setting. Most items are one text element or a rule; a code block is
//! a bordered card and a table is a grid of aligned cells. The scrolling viewport lays them out,
//! Ctrl + mouse wheel zooms the text in small steps, and dropping a file onto the window opens it,
//! replacing the current document. The shown file reloads when it changes on disk. The text can be
//! selected and copied with the mouse, Ctrl+A and Ctrl+C, or the right-click menu. The document's
//! mode, chosen in its toolbar, is Read or Source Edit; Source Edit edits the Markdown text and Ctrl+S
//! saves it, with unsaved edits asked about before the file is left.

#![forbid(unsafe_code)]

mod dialog;
mod document;
mod edits;
mod language;
#[cfg(feature = "measure")]
pub mod measure;
mod mode;
mod source;
mod watch;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dialog::{Dialog, Failure, Next};
use document::Document;
use mode::Mode;
use nagira_core::open_files::{self, OpenFile, PathBytes};
use nagira_core::settings::{self, Accent, Settings, ThemeMode};
use nagira_core::{CoreError, Source};
use nagira_i18n::{Localizer, Message};
use nagira_markdown::parse;
use nagira_render::{Cell, ColumnAlign, Item, Role, Row, Span, Style, Table};
use rune::el::{Align, GridTrack};
use rune::tok::{self, type_};
use rune::{
    Cursor, Cx, Drag, El, FileDialogOptions, GrowthSpec, Icon, KeyEvent, Label, Live, MagnifyEvent,
    Phase, PointerPress, PopupItem, PopupMenu, ScrollPos, ScrollSpec, SelectionMenuContext,
    Shortcut, SpanBox, Tx, Waker, WheelEvent, col, el, icon, labels, row, spacer, text,
};
use watch::Watch;

pub use edits::quit_request;

/// The settings file, in the config folder.
const SETTINGS_FILE: &str = "settings.txt";
/// The list of open files, in the config folder.
const OPEN_FILES_FILE: &str = "open-files.txt";
/// How the list of open files stores paths.
const PATHS: PathBytes = PathBytes {
    encode: nagira_platform::path_bytes,
    decode: nagira_platform::path_from_bytes,
};

/// The view state: the list of open files, the document being shown, and the text zoom.
#[derive(Clone, Debug)]
pub struct State {
    /// The display items of the shown document, in document order, as the rendered page shows them.
    pub items: Vec<Item>,
    /// Counts the replacements of `items`. The rendered rows carry it in their keys, so a new
    /// document is measured afresh instead of reusing the heights of the one before.
    items_revision: u64,
    /// The shown document's text as the editor holds it, with its unsaved edits. `None` when nothing
    /// is open.
    doc: Option<Document>,
    /// How the shown document is presented.
    mode: Mode,
    /// The open files, in list order. The panel lists them; the shown document is `files[active]`.
    files: Vec<Listed>,
    /// The index into `files` of the document being shown, or `None` when nothing is open.
    active: Option<usize>,
    /// Whether the left panel is shown.
    panel_open: bool,
    /// Watches the shown file for changes on disk. Started by [`setup`]; `None` until then.
    watch: Option<Watch>,
    /// The latest change the watcher thread has seen, waiting for the UI thread to apply it.
    changes: Arc<Mutex<Option<Change>>>,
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
    /// Set when the saved settings could not be read, so they are not written over.
    keep_settings_file: bool,
    /// Set when the saved file list could not be read, so it is not written over.
    keep_list_file: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            items_revision: 0,
            doc: None,
            mode: Mode::default(),
            files: Vec::new(),
            active: None,
            panel_open: true,
            watch: None,
            changes: Arc::default(),
            font_steps: 0,
            pending_notches: 0.0,
            scroll_y: 0.0,
            viewport_h: 0.0,
            scroll_max_y: 0.0,
            thumb_top: Arc::new(Live::new(0.0)),
            thumb_len: Arc::new(Live::new(0.0)),
            grab_scroll: 0.0,
            dialog: None,
            settings: Settings::default(),
            config_dir: None,
            localizer: Arc::new(Localizer::for_locale(None)),
            system_tag: None,
            keep_settings_file: false,
            keep_list_file: false,
        }
    }
}

/// A file in the list: what it is, and whether it was last found missing. A missing file stays in
/// the list, struck through, until it is found again or closed.
#[derive(Clone, Debug)]
struct Listed {
    file: OpenFile,
    missing: bool,
}

impl State {
    /// Creates view state for `items` at the default text size, with no file list.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }

    /// The path of the shown document, or `None` when nothing is open.
    pub fn shown_path(&self) -> Option<&Path> {
        self.active
            .and_then(|i| self.files.get(i))
            .map(|listed| listed.file.path.as_path())
    }

    /// Font scale for the text zoom: 1.0 at the default size.
    fn font_scale(&self) -> f32 {
        1.0 + self.font_steps as f32 * FONT_ZOOM_STEP
    }

    /// Applies wheel notches to the text zoom, one whole notch per font step.
    fn zoom_by_notches(&mut self, notches: f32) {
        if !notches.is_finite() {
            return;
        }
        self.pending_notches += notches;
        let steps = self.pending_notches.trunc();
        if steps == 0.0 {
            return;
        }
        self.pending_notches -= steps;
        self.font_steps = self
            .font_steps
            .saturating_add(steps as i32)
            .clamp(MIN_FONT_ZOOM_STEPS, MAX_FONT_ZOOM_STEPS);
    }
}

impl State {
    /// Lists a file saved last time. It is marked missing when it is no longer there. A file
    /// listed already is left as it is.
    fn restore(&mut self, file: OpenFile) {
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
    fn mark_opened(&mut self, index: usize) {
        let newest = self.files.iter().map(|listed| listed.file.opened_at).max();
        if let Some(listed) = self.files.get_mut(index) {
            listed.file.opened_at = now_secs().max(newest.map_or(0, |at| at + 1));
        }
        self.save_open_files();
    }

    /// Lists `path` opened now, unless it is listed already. Returns its index in the list.
    fn join(&mut self, path: PathBuf) -> usize {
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
    fn index_of(&self, path: &Path) -> Option<usize> {
        self.files
            .iter()
            .position(|listed| listed.file.path == path)
    }

    /// Makes `loaded` the shown document, with its display items.
    fn show_loaded(&mut self, loaded: Loaded) {
        self.doc = Some(Document::from_text(&loaded.text, loaded.has_bom));
        self.items = loaded.items;
        self.items_revision += 1;
    }

    /// Shows that `what` could not be done. A dialog that is open comes back afterwards.
    fn report(&mut self, what: Message, detail: &dyn std::fmt::Display) {
        tracing::warn!("{}: {detail}", what.id());
        let then = match self.dialog.take() {
            Some(Dialog::Error(earlier)) => earlier.then,
            other => other.map(Box::new),
        };
        self.dialog = Some(Dialog::Error(Failure {
            what,
            detail: detail.to_string(),
            then,
        }));
    }

    /// Replaces the shown document with a newer reading of the same file, keeping the caret.
    fn reload_shown(&mut self, loaded: Loaded) {
        let earlier = self.doc.take();
        self.show_loaded(loaded);
        if let (Some(doc), Some(earlier)) = (self.doc.as_mut(), earlier) {
            doc.keep_caret(&earlier);
        }
    }

    /// Makes `files[index]` the shown document if it can be read, and reports whether it was. A
    /// file that is gone is marked missing; the shown document stays as it was.
    fn show_index(&mut self, index: usize) -> bool {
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
    fn save_open_files(&mut self) {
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
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// A file read for display: its text without the BOM, whether it had a BOM, and the display items
/// of the text.
#[derive(Debug)]
struct Loaded {
    text: String,
    has_bom: bool,
    items: Vec<Item>,
}

/// Reads `path` as a Markdown document. Loading never writes the file.
fn load_file(path: &Path) -> Result<Loaded, CoreError> {
    let source = Source::load(path)?;
    let text = source.text().to_owned();
    let items = nagira_render::items(&parse(&text));
    Ok(Loaded {
        text,
        has_bom: source.has_bom(),
        items,
    })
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

/// What the watcher thread found for the shown file, on its way to the UI thread.
#[derive(Debug)]
enum Change {
    /// The file is there and was read again.
    Read { path: PathBuf, loaded: Loaded },
    /// The file is there and cannot be read as a document.
    Unreadable { path: PathBuf, detail: String },
    /// The file is no longer at its path: it was deleted, renamed or moved.
    Gone(PathBuf),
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
            Err(err) => {
                s.keep_settings_file = true;
                s.report(Message::OwnFilesFailed, &err);
            }
        }
        match open_files::load(&dir.join(OPEN_FILES_FILE), PATHS) {
            Ok(saved) => {
                for file in saved {
                    s.restore(file);
                }
            }
            Err(err) => {
                s.keep_list_file = true;
                s.report(Message::OwnFilesFailed, &err);
            }
        }
    }
    use_language(&mut s);
    if let Some(path) = path {
        let path = open_files::resolve(path);
        match load_file(&path) {
            Ok(loaded) => {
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

/// Starts watching the shown file. The app calls this once, at startup, with its waker. When the
/// file changes, the watcher thread reads and parses it, and wakes the app so [`poll`] applies it.
pub fn setup(s: &mut State, wake: Waker) {
    let changes = s.changes.clone();
    let watch = Watch::spawn(move |path| {
        let change = match load_file(path) {
            Ok(loaded) => Change::Read {
                path: path.to_path_buf(),
                loaded,
            },
            Err(_) if !path.exists() => Change::Gone(path.to_path_buf()),
            Err(err) => Change::Unreadable {
                path: path.to_path_buf(),
                detail: err.to_string(),
            },
        };
        if let Ok(mut slot) = changes.lock() {
            *slot = Some(change);
            wake();
        }
    });
    match watch {
        Ok(watch) => {
            watch.target(s.shown_path());
            s.watch = Some(watch);
        }
        Err(err) => tracing::warn!("cannot watch files for changes: {err}"),
    }
}

/// Applies a change the watcher thread has seen. Runs on the UI thread at each app poll.
pub fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    apply_pending(s)
}

/// Takes the pending change, if any, and applies it. A file that was read again is shown when it
/// is the shown file; scroll and zoom are kept, and unsaved edits are never replaced silently. A file
/// that is gone is struck through in the list, and the shown document stays on screen.
fn apply_pending(s: &mut State) -> bool {
    let Some(change) = s.changes.lock().ok().and_then(|mut slot| slot.take()) else {
        return false;
    };
    match change {
        Change::Read { path, loaded } => {
            let marked = set_missing(s, &path, false);
            if s.shown_path() != Some(path.as_path()) {
                return marked;
            }
            edits::apply_disk(s, loaded) || marked
        }
        Change::Unreadable { path, detail } => {
            let shown = s.shown_path() == Some(path.as_path());
            if shown {
                s.report(Message::OpenFailed, &detail);
            }
            set_missing(s, &path, false) || shown
        }
        Change::Gone(path) => set_missing(s, &path, true),
    }
}

/// Marks the listed file at `path` missing or present. Returns whether its mark changed.
fn set_missing(s: &mut State, path: &Path, missing: bool) -> bool {
    match s.files.iter_mut().find(|listed| listed.file.path == path) {
        Some(listed) if listed.missing != missing => {
            listed.missing = missing;
            true
        }
        _ => false,
    }
}

/// Points the watcher at the shown file, after the shown file changes.
fn watch_shown(s: &State) {
    if let Some(watch) = &s.watch {
        watch.target(s.shown_path());
    }
}

/// Opens the first file dropped on the window: it joins the list and is shown. A failed load
/// keeps the current document and title. The dropped file is only ever read.
fn drop_open(s: &mut State, files: &[PathBuf], tx: &mut rune::Tx) {
    if let Some(path) = files.first() {
        edits::leave_or_run(s, tx, Next::Open(open_files::resolve(path)));
    }
}

/// Asks the OS for a file to open; the answer joins the list and is shown on a later frame.
fn open_file_dialog(s: &mut State, tx: &mut Tx) {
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
fn run_next(s: &mut State, tx: &mut Tx, next: Next) {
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
fn open_path(s: &mut State, tx: &mut Tx, path: PathBuf) {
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
fn leave_listed(s: &mut State, tx: &mut Tx, index: usize, next: fn(PathBuf) -> Next) {
    if let Some(listed) = s.files.get(index) {
        let path = listed.file.path.clone();
        edits::leave_or_run(s, tx, next(path));
    }
}

/// Shows `files[index]` as the document, scrolled to its top, and names the window. The file that
/// is shown already keeps its unsaved edits, so it is not read again.
fn show_file(s: &mut State, tx: &mut Tx, index: usize) {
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
fn close_file(s: &mut State, tx: &mut Tx, index: usize) {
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
        _ => None,
    };
}

/// Chooses a document mode, unless it is not built yet. Leaving Source Edit rebuilds the rendered
/// page from the edited text, so Read shows the edits.
fn set_mode(s: &mut State, tx: &mut Tx, mode: Mode) {
    if !mode.available() || mode == s.mode {
        return;
    }
    if mode == Mode::Read
        && let Some(doc) = &s.doc
    {
        s.items = nagira_render::items(&parse(doc.text()));
        s.items_revision += 1;
    }
    s.mode = mode;
    if mode == Mode::Source {
        tx.focus(source::EDITOR_KEY, false);
    }
}

/// Handles the window's shortcuts before any focused element sees the key: Ctrl+S saves the shown
/// document, and the mode shortcuts choose a mode. A dialog open over the window takes the keys
/// instead.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.dialog.is_some() {
        return false;
    }
    if s.mode == Mode::Source && source::editor_key(s, ev, tx) {
        return true;
    }
    if edits::is_save_key(ev, tx) {
        edits::save(s);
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

/// Applies a theme choice and saves it.
fn set_theme(s: &mut State, mode: ThemeMode) {
    s.settings.theme = mode;
    save_settings(s);
}

/// Applies an accent choice and saves it.
fn set_accent(s: &mut State, accent: Accent) {
    s.settings.accent = accent;
    save_settings(s);
}

/// Makes the picked language the app's text, or the system's when none is picked. Rune's own menu
/// words follow it.
fn use_language(s: &mut State) {
    let tag = s.settings.language.as_deref().or(s.system_tag.as_deref());
    s.localizer = Arc::new(Localizer::for_locale(tag));
    language::apply(&s.localizer);
}

/// Picks the app's language, or the system's with `None`. The text and the window title change at
/// once, and the choice is saved.
fn set_language(s: &mut State, tx: &mut Tx, language: Option<String>) {
    s.settings.language = language;
    use_language(s);
    tx.set_title(window_title(s));
    save_settings(s);
}

/// Saves the settings when there is a config folder. A failed save is reported; the choice still
/// applies for this run.
fn save_settings(s: &mut State) {
    let Some(dir) = &s.config_dir else {
        return;
    };
    if s.keep_settings_file {
        return;
    }
    if let Err(err) = settings::save(&dir.join(SETTINGS_FILE), &s.settings) {
        s.report(Message::OwnFilesFailed, &err);
    }
}

/// Whether the window draws its dark theme: the chosen mode, or the system's setting for auto.
fn is_dark(mode: ThemeMode, system_dark: bool) -> bool {
    match mode {
        ThemeMode::Light => false,
        ThemeMode::Auto => system_dark,
        ThemeMode::Dark => true,
    }
}

/// The accent color for `accent`: the system's accent, or Rune's named accent for the appearance.
fn accent_color(accent: Accent, dark: bool, system: rune::Color) -> rune::Color {
    match accent {
        Accent::System => system,
        Accent::Blue => tok::accent(0, dark),
        Accent::Purple => tok::accent(1, dark),
        Accent::Pink => tok::accent(2, dark),
        Accent::Orange => tok::accent(3, dark),
        Accent::Green => tok::accent(4, dark),
        Accent::Graphite => tok::accent(5, dark),
    }
}

/// The file name the panel shows for `path`.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// The app view: the toolbar across the top, then the toggle, the optional file panel on the left
/// and the document area filling the rest, with its own toolbar over a centered page column. A
/// dialog, when open, covers the window.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let system_accent = cx.accent();
    let dark = is_dark(s.settings.theme, cx.system_dark());
    let t = theme(dark);
    let link = accent_color(s.settings.accent, dark, system_accent);
    let scale = s.font_scale();
    let mut body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .child(toggle_col(s, &t));
    if s.panel_open {
        body = body.child(panel_col(s, &t, panel_fill(dark)));
    }
    let mut root = col()
        .key("app")
        .w_full()
        .h_full()
        .fill(t.bg)
        .on_magnify(magnify_zoom)
        .on_wheel(wheel_zoom)
        .on_drop_files(drop_open)
        .child(toolbar(s, &t))
        .child(body.child(doc_area(s, &t, link, scale)));
    match &s.dialog {
        Some(Dialog::Settings) => root = root.child(settings_scrim(s, &t, dark, system_accent)),
        Some(Dialog::Prompt(prompt)) => {
            root = root.child(dialog::prompt_scrim(s, prompt, &t, link));
        }
        Some(Dialog::Error(failure)) => {
            root = root.child(dialog::error_scrim(s, failure, &t, link));
        }
        None => {}
    }
    root
}

/// The app toolbar across the top of the window. Its icons sit at the right, settings first.
fn toolbar(s: &State, t: &tok::Theme) -> El {
    row()
        .key("toolbar")
        .w_full()
        .items_center()
        .px(PANEL_PAD_X)
        .py(PANEL_PAD_Y)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.separator)
        .child(spacer())
        .child(
            icon_button(
                "settings-button",
                &ICON_SETTINGS,
                s.localizer.text(Message::Settings),
                t,
            )
            .on_press(open_settings),
        )
}

/// The settings dialog over the window: a scrim that dims the window, with the card holding the
/// theme and accent choices. The card is modal, so a press on the scrim or Escape closes it.
fn settings_scrim(s: &State, t: &tok::Theme, dark: bool, system_accent: rune::Color) -> El {
    let link = accent_color(s.settings.accent, dark, system_accent);
    let localizer = &s.localizer;
    let title = localizer.text(Message::Settings);
    let card = col()
        .key("settings-dialog")
        .role("dialog")
        .label(title.clone())
        .modal(true, close_dialog)
        .w(SETTINGS_WIDTH)
        .padding(SETTINGS_PAD)
        .gap(SETTINGS_GAP)
        .radius(SETTINGS_RADIUS)
        .fill(t.card)
        .border(BORDER_WIDTH, t.separator)
        .child(
            row()
                .w_full()
                .items_center()
                .child(text(title).font(type_::TITLE).color(t.text))
                .child(spacer())
                .child(
                    icon_button(
                        "settings-close",
                        &ICON_CLOSE,
                        localizer.text(Message::CloseSettings),
                        t,
                    )
                    .on_press(close_dialog),
                ),
        )
        .child(setting_group(
            localizer.text(Message::Theme),
            t,
            ThemeMode::ALL
                .into_iter()
                .map(|mode| theme_choice(localizer, mode, s.settings.theme, link, t)),
        ))
        .child(setting_group(
            localizer.text(Message::Accent),
            t,
            Accent::ALL.into_iter().map(|accent| {
                let color = accent_color(accent, dark, system_accent);
                accent_swatch(localizer, accent, s.settings.accent, color, t)
            }),
        ))
        .child(language_group(s, t, link));
    scrim("settings-scrim", card)
}

/// A scrim over the whole window, dimming it, with `card` centered on it.
fn scrim(key: &str, card: El) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rune::Color::BLACK.alpha(SCRIM_ALPHA))
        .center()
        .child(card)
}

/// A titled group of settings choices, laid out in one row.
fn setting_group(title: String, t: &tok::Theme, choices: impl Iterator<Item = El>) -> El {
    col()
        .w_full()
        .gap(SETTINGS_GROUP_GAP)
        .child(text(title).font(type_::LABEL).color(t.text_secondary))
        .child(row().w_full().gap(CHOICE_GAP).children(choices))
}

/// The language picker: the system's language first, then each language the app ships, one row
/// each. The language in effect is filled with the accent.
fn language_group(s: &State, t: &tok::Theme, link: rune::Color) -> El {
    let current = s.settings.language.as_deref();
    let system = choice(
        "language-system".to_owned(),
        s.localizer.text(Message::LanguageSystem),
        current.is_none(),
        link,
        t,
    )
    .w_full()
    .on_press(|s: &mut State, tx: &mut Tx| set_language(s, tx, None));
    let shipped = nagira_i18n::languages().map(|language| {
        choice(
            format!("language-{}", language.tag),
            language.name.to_owned(),
            current == Some(language.tag),
            link,
            t,
        )
        .w_full()
        .on_press(move |s: &mut State, tx: &mut Tx| {
            set_language(s, tx, Some(language.tag.to_owned()));
        })
    });
    col()
        .w_full()
        .gap(SETTINGS_GROUP_GAP)
        .child(
            text(s.localizer.text(Message::Language))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .children(std::iter::once(system).chain(shipped))
}

/// A theme choice: the one in effect is filled with the accent.
fn theme_choice(
    localizer: &Localizer,
    mode: ThemeMode,
    current: ThemeMode,
    link: rune::Color,
    t: &tok::Theme,
) -> El {
    choice(
        format!("theme-{mode:?}"),
        language::theme_name(localizer, mode),
        mode == current,
        link,
        t,
    )
    .grow(1.0)
    .on_press(move |s: &mut State| set_theme(s, mode))
}

/// A text button in the settings dialog, filled with the accent when it is the current choice. The
/// caller sets its width.
fn choice(key: String, label: String, selected: bool, link: rune::Color, t: &tok::Theme) -> El {
    let (fill, label_ink) = if selected {
        (link, rune::Color::WHITE)
    } else {
        (t.control_track, t.text)
    };
    el().key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(CHOICE_HEIGHT)
        .radius(PANEL_RADIUS)
        .center()
        .fill(fill)
        .hover(t.hover)
        .press(t.press)
        .child(text(label).font(type_::BODY).color(label_ink))
}

/// An accent swatch: a disc in the accent's color, ringed when it is the current choice.
fn accent_swatch(
    localizer: &Localizer,
    accent: Accent,
    current: Accent,
    color: rune::Color,
    t: &tok::Theme,
) -> El {
    let ring = if accent == current {
        t.text
    } else {
        rune::Color::TRANSPARENT
    };
    el().key(format!("accent-{accent:?}"))
        .role("button")
        .label(language::accent_label(localizer, accent))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(SWATCH_SIZE, SWATCH_SIZE)
        .radius(SWATCH_SIZE / 2.0)
        .fill(color)
        .border(SWATCH_RING, ring)
        .on_press(move |s: &mut State| set_accent(s, accent))
}

/// The thin left column holding the panel toggle, always present so the panel can be reopened.
fn toggle_col(s: &State, t: &tok::Theme) -> El {
    let (glyph, message) = if s.panel_open {
        (&ICON_CHEVRON_LEFT, Message::HideFilePanel)
    } else {
        (&ICON_CHEVRON_RIGHT, Message::ShowFilePanel)
    };
    col()
        .key("toggle-col")
        .h_full()
        .fill(t.bg)
        .items_center()
        .py(PANEL_PAD_Y)
        .child(
            icon_button("panel-toggle", glyph, s.localizer.text(message), t).on_press(toggle_panel),
        )
}

/// The left panel: a toolbar with the open button over the scrollable list of open files.
fn panel_col(s: &State, t: &tok::Theme, fill: rune::Color) -> El {
    col()
        .key("panel")
        .w(PANEL_WIDTH)
        .h_full()
        .fill(fill)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.separator)
        .child(panel_toolbar(s, t))
        .child(file_list(s, t))
}

/// The file panel's background, one step darker than the window's. Rune's theme does not define a
/// color darker than the window background, so this is set here, per appearance.
fn panel_fill(dark: bool) -> rune::Color {
    if dark {
        rune::oklch(0.15, 0.004, 265.0)
    } else {
        rune::oklch(0.93, 0.004, 265.0)
    }
}

/// The panel toolbar: the open-file button.
fn panel_toolbar(s: &State, t: &tok::Theme) -> El {
    row()
        .key("panel-toolbar")
        .w_full()
        .items_center()
        .px(PANEL_PAD_X)
        .py(PANEL_PAD_Y)
        .child(
            icon_button(
                "open-button",
                &ICON_OPEN,
                s.localizer.text(Message::OpenFile),
                t,
            )
            .on_press(open_file_dialog),
        )
}

/// The scrollable list of open files.
fn file_list(s: &State, t: &tok::Theme) -> El {
    col()
        .key("file-list")
        .w_full()
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(PANEL_PAD_X)
        .pb(PANEL_PAD_Y)
        .gap(PANEL_GAP)
        .children(
            s.files
                .iter()
                .enumerate()
                .map(|(index, listed)| file_item(s, index, listed, t)),
        )
}

/// One file row in the panel: the name, which shows the file when pressed. A right press opens the
/// item menu, whose Close item closes the file. The name stays on one line and fades out at the end
/// of the row when it is too long. A file that is missing has its name struck through.
fn file_item(s: &State, index: usize, listed: &Listed, t: &tok::Theme) -> El {
    let active = s.active == Some(index);
    let name = file_name(&listed.file.path);
    let mut label = text(name.as_str())
        .key(format!("file-name-{index}"))
        .font(PANEL_ITEM_FONT)
        .color(t.text);
    if listed.missing {
        label = label.strike(0, name.len(), None);
    }
    row()
        .key(format!("file-{index}"))
        .w_full()
        .items_center()
        .px(ITEM_PAD_X)
        .py(ITEM_PAD_Y)
        .radius(ITEM_RADIUS)
        .fill(if active {
            t.control_track
        } else {
            rune::Color::TRANSPARENT
        })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut State, tx: &mut Tx| leave_listed(s, tx, index, Next::Show))
        .on_secondary_press(move |_: &mut State, press, tx: &mut Tx| {
            open_file_menu(press, index, tx);
        })
        .child(
            el().w_full()
                .clip_fade_x_edges(0.0, PANEL_FADE)
                .child(label),
        )
}

/// Opens the item menu for `files[index]` at the press point. Its Close item closes the file.
fn open_file_menu(press: PointerPress, index: usize, tx: &mut Tx) {
    let menu = PopupMenu::new().item(PopupItem::new(CLOSE_FILE, labels::label(Label::Close)));
    tx.popup_menu(
        menu,
        press,
        move |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
            if picked == Some(CLOSE_FILE) {
                leave_listed(s, tx, index, Next::Close);
            }
        },
    );
}

/// A square icon button: the glyph tinted with the theme text, pressable and focusable.
fn icon_button(
    key: impl Into<String>,
    glyph: &'static Icon,
    label: impl Into<String>,
    t: &tok::Theme,
) -> El {
    el().key(key.into())
        .role("button")
        .label(label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(ICON_BUTTON, ICON_BUTTON)
        .radius(PANEL_RADIUS)
        .center()
        .hover(t.hover)
        .press(t.press)
        .child(icon(glyph, ICON_SIZE).color(t.text))
}

/// The document area: its toolbar over the scrolling page column and the scroll track.
fn doc_area(s: &State, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    col()
        .key("doc-column")
        .w_full()
        .grow(1.0)
        .h_full()
        .child(doc_toolbar(s, t))
        .child(
            row()
                .key("doc-row")
                .grow(1.0)
                .h_full()
                .child(
                    col()
                        .key("doc-area")
                        .grow(1.0)
                        .h_full()
                        .items_center()
                        .child(doc_viewport(s, t, link, scale)),
                )
                .child(scroll_track(s, t)),
        )
}

/// The toolbar of the document area: the mode button, and a note while the document has unsaved
/// edits.
fn doc_toolbar(s: &State, t: &tok::Theme) -> El {
    let unsaved = if s.doc.as_ref().is_some_and(Document::is_dirty) {
        text(s.localizer.text(Message::UnsavedChanges))
            .font(type_::LABEL)
            .color(t.text_secondary)
    } else {
        el()
    };
    row()
        .key("doc-toolbar")
        .w_full()
        .items_center()
        .px(PANEL_PAD_X)
        .py(PANEL_PAD_Y)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.separator)
        .child(mode::button(s.mode, t, &s.localizer))
        .child(spacer())
        .child(unsaved)
}

/// The scrolling page column, centered and capped at the page width. It holds the rendered items,
/// or the source editor when the Source Edit mode shows the shown document.
fn doc_viewport(s: &State, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    let content = match (s.mode, &s.doc) {
        (Mode::Source, Some(doc)) => source::editor(doc, t, scale),
        _ => rendered_items(s, t, link, scale),
    };
    col()
        .key("doc")
        .w_full()
        .max_w(PAGE_WIDTH)
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset_state(track_scroll)
        .selection_group(true)
        .selection_menu(doc_menu, doc_menu_pick)
        .px(PAGE_PAD_X)
        .py(PAGE_PAD_Y)
        .child(content)
}

/// The rendered page's items, built only near the viewport: the rest is spacing that Rune sizes
/// from the estimate, then the measured heights. A row's key carries the items revision and the
/// zoom, so a new document or a zoom measures the rows again.
fn rendered_items(s: &State, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    let t = *t;
    let prefix = format!("{}-{}-", s.items_revision, scale.to_bits());
    col()
        .w_full()
        .growth(GrowthSpec::default())
        .gap(ITEM_GAP)
        .virtual_rows_version((s.items_revision, scale.to_bits()))
        .virtual_rows(
            s.items.len(),
            ESTIMATED_ITEM_HEIGHT * scale,
            move |_: &State, i| Cow::Owned(format!("{prefix}{i}")),
            move |s: &State, i| item_el(&s.items[i], &t, link, scale),
        )
}

/// The track on the document's right edge, holding the scroll thumb. The track keeps its width
/// while the document fits, so the page doesn't shift when the thumb appears; the thumb has no
/// length then and draws nothing.
fn scroll_track(s: &State, t: &tok::Theme) -> El {
    col()
        .key("scroll-track")
        .h_full()
        .w(SCROLL_BAR_WIDTH)
        .child(
            el().key("scroll-spacer")
                .w_full()
                .live_height(&*s.thumb_top),
        )
        .child(
            el().key("scroll-thumb")
                .w_full()
                .live_height(&*s.thumb_len)
                .radius(SCROLL_BAR_WIDTH / 2.0)
                .fill(t.control_off)
                .on_drag(drag_thumb),
        )
}

/// Scrolls the document as the thumb is dragged: the thumb's travel maps onto the scroll range.
fn drag_thumb(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    if drag.phase == Phase::Down {
        s.grab_scroll = s.scroll_y;
    }
    let (_, len) = thumb_geometry(s.scroll_y, s.scroll_max_y, s.viewport_h);
    let travel = s.viewport_h - len;
    if travel <= 0.0 {
        return;
    }
    let offset = s.grab_scroll + drag.dy * s.scroll_max_y / travel;
    tx.scroll_to_y("doc", offset.max(0.0).min(s.scroll_max_y));
}

/// The scroll thumb's top and length in points, in a track as tall as the viewport. The length is
/// the viewport's share of the content, at least [`SCROLL_THUMB_MIN`]; the top follows the offset.
/// Without a scroll range there is no thumb: both are 0.
fn thumb_geometry(offset: f32, max: f32, viewport: f32) -> (f32, f32) {
    if max <= 0.0 || viewport <= 0.0 {
        return (0.0, 0.0);
    }
    let content = viewport + max;
    let len = (viewport * viewport / content)
        .max(SCROLL_THUMB_MIN)
        .min(viewport);
    let top = (viewport - len) * (offset / max).clamp(0.0, 1.0);
    (top, len)
}

/// The pick id of the context menu's Select All item.
const SELECT_ALL: &str = "select-all";

/// Adds Select All below Rune's Copy item in the menu it opens on the document's text.
fn doc_menu(_s: &State, _ctx: &SelectionMenuContext, menu: PopupMenu) -> PopupMenu {
    menu.separator().item(select_all_item())
}

/// Selects the whole document when Select All is picked. Copy is Rune's own item.
fn doc_menu_pick(_s: &mut State, id: &str, _ctx: &SelectionMenuContext, tx: &mut Tx) {
    if id == SELECT_ALL {
        tx.select_all_text("doc");
    }
}

/// The Select All item, with its keyboard shortcut shown beside it.
fn select_all_item() -> PopupItem {
    let item = PopupItem::new(SELECT_ALL, labels::label(Label::SelectAll));
    match "mod+a".parse::<Shortcut>() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(_) => item,
    }
}

/// Handles Ctrl + wheel magnification (notched wheels and pixel-precise Ctrl + scroll).
fn magnify_zoom(s: &mut State, e: MagnifyEvent, tx: &mut Tx) -> bool {
    if !e.wheel || e.cancelled {
        return false;
    }
    let notches = match e.ticks {
        Some(ticks) if ticks != 0.0 => ticks,
        // Pixel-precise Ctrl + scroll reports `dy / 200`; one notch is delta 0.2.
        _ => e.delta / WHEEL_NOTCH_MAGNIFY_DELTA,
    };
    if !notches.is_finite() || notches == 0.0 {
        return false;
    }
    let old_scale = s.font_scale();
    s.zoom_by_notches(notches);
    anchor_zoom(s, old_scale, tx);
    true
}

/// Handles Ctrl + wheel on platforms where it arrives as a wheel event (macOS).
fn wheel_zoom(s: &mut State, e: WheelEvent, tx: &mut Tx) -> bool {
    if !e.mods.ctrl || e.mods.alt || e.touch || e.cancelled {
        return false;
    }
    let notches = match e.ticks {
        Some(ticks) if ticks != 0.0 => ticks,
        _ => e.dy / WHEEL_NOTCH_POINTS,
    };
    if !notches.is_finite() || notches == 0.0 {
        return false;
    }
    let old_scale = s.font_scale();
    s.zoom_by_notches(notches);
    anchor_zoom(s, old_scale, tx);
    true
}

/// Records where the document viewport is scrolled, so a zoom can keep its center anchored, and
/// moves the scroll thumb. The view never reads these, so `live_only` keeps a scroll from
/// rebuilding the whole document; the thumb moves through live values instead.
fn track_scroll(s: &mut State, pos: ScrollPos, tx: &mut Tx) {
    s.scroll_y = pos.offset[1];
    s.viewport_h = pos.viewport[1];
    s.scroll_max_y = pos.max[1].max(0.0);
    let (top, len) = thumb_geometry(s.scroll_y, s.scroll_max_y, s.viewport_h);
    s.thumb_top.set(top);
    s.thumb_len.set(len);
    tx.live_only();
}

/// Keeps the viewport center fixed when a zoom changed the font scale: the text the reader is
/// looking at stays under their eyes instead of drifting, as it does when the scroll offset is
/// simply kept while the content grows.
fn anchor_zoom(s: &State, old_scale: f32, tx: &mut Tx) {
    let new_scale = s.font_scale();
    if old_scale <= 0.0 || new_scale <= 0.0 || new_scale == old_scale {
        // Exact equality is intended: the scale only changes in whole zoom steps.
        return;
    }
    let target = anchored_scroll(s.scroll_y, s.viewport_h, new_scale / old_scale);
    tx.scroll_to_y("doc", target);
}

/// The scroll offset that keeps the viewport center fixed when the font scale changes by `r`.
/// Text grows with the zoom, so a point at content offset `scroll + h / 2` moves to
/// `(scroll + h / 2) * r`; requiring it to stay at the center (`scroll' + h / 2`) gives
/// `r * scroll + (r - 1) * h / 2`.
fn anchored_scroll(scroll: f32, viewport_h: f32, r: f32) -> f32 {
    r * scroll + (r - 1.0) * viewport_h / 2.0
}

/// Paints one display item.
fn item_el(item: &Item, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    match item {
        Item::Row(row) => row_el(row, t, link, scale),
        Item::Table(table) => table_el(table, t, link, scale),
    }
}

/// Paints one display row.
fn row_el(row: &Row, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    match row.role {
        Role::ThematicBreak => el()
            .w_full()
            .h(1.0)
            .fill(t.separator)
            .pl(row.depth as f32 * INDENT),
        Role::CodeBlock => code_el(row, t, scale),
        _ => text(row.text.as_str())
            .font(font(row.role, scale))
            .color(t.text)
            .wrap()
            .selectable(true)
            .spans(rune_spans(&row.spans, link))
            .span_boxes(rune_code_boxes(&row.spans, t))
            .text_decorations(rune_decorations(&row.spans))
            .selection_color(selection_fill(t))
            .pl(row.depth as f32 * INDENT),
    }
}

/// The highlight under selected document text: a lighter gray, taken from the text color so it is
/// light on the dark theme and dark-gray-tinted on the light one.
fn selection_fill(t: &tok::Theme) -> rune::Color {
    t.text.alpha(SELECTION_ALPHA)
}

/// Paints a code block in a bordered card whose text wraps inside it.
fn code_el(row: &Row, t: &tok::Theme, scale: f32) -> El {
    let card = el()
        .role("code")
        .w_full()
        .fill(t.card)
        .border(BORDER_WIDTH, t.card_border)
        .radius(CARD_RADIUS)
        .clip_rounded(CARD_RADIUS)
        .px(CODE_PAD_X)
        .py(CODE_PAD_Y)
        .child(
            text(row.text.as_str())
                .w_full()
                .font(code_font(scale))
                .color(t.text)
                .wrap()
                .selectable(true)
                .selection_color(selection_fill(t)),
        );
    let indent = row.depth as f32 * INDENT;
    if indent > 0.0 {
        el().w_full().pl(indent).child(card)
    } else {
        card
    }
}

/// Paints a table as a grid with shared columns, grid lines and per-column alignment.
fn table_el(table: &Table, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    let columns = table
        .alignments
        .len()
        .max(table.head.len())
        .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
    let wrapper = el().w_full().pl(table.depth as f32 * INDENT);
    if columns == 0 {
        return wrapper;
    }
    let rows = table.rows.len() + 1;
    let tracks = vec![GridTrack::auto(); columns];
    let mut grid = el()
        .role("table")
        .w_full()
        .grid_columns(&tracks)
        .row_count(rows)
        .column_count(columns)
        .fill(t.card)
        .radius(CARD_RADIUS)
        .border(BORDER_WIDTH, t.card_border)
        .clip_rounded(CARD_RADIUS);
    for row in 0..rows {
        let header = row == 0;
        let cells = if header {
            table.head.as_slice()
        } else {
            table.rows.get(row - 1).map_or(&[][..], Vec::as_slice)
        };
        for (column, cell) in cells.iter().enumerate() {
            let slot = CellSlot {
                column,
                columns,
                row,
                rows,
                header,
            };
            let alignment = table.alignments.get(column).copied().unwrap_or_default();
            grid = grid.child(cell_el(cell, slot, alignment, t, link, scale));
        }
    }
    wrapper.child(grid)
}

/// Where one cell sits in the table grid, for accessible indices and grid lines.
#[derive(Clone, Copy)]
struct CellSlot {
    column: usize,
    columns: usize,
    row: usize,
    rows: usize,
    header: bool,
}

/// Paints one table cell: text aligned inside its grid column, with grid lines.
fn cell_el(
    cell: &Cell,
    slot: CellSlot,
    alignment: ColumnAlign,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
) -> El {
    let font = if slot.header {
        table_head_font(scale)
    } else {
        body_font(scale)
    };
    // Border sides run top, right, bottom, left; the container draws the outer frame.
    let border = [
        0.0,
        if slot.column + 1 < slot.columns {
            BORDER_WIDTH
        } else {
            0.0
        },
        if slot.row + 1 < slot.rows {
            BORDER_WIDTH
        } else {
            0.0
        },
        0.0,
    ];
    let style = text(cell.text.as_str())
        .role(if slot.header { "columnheader" } else { "cell" })
        .row_index(slot.row + 1)
        .column_index(slot.column + 1)
        .font(font)
        .color(t.text)
        .wrap()
        .align(rune_align(alignment))
        .spans(rune_spans(&cell.spans, link))
        .span_boxes(rune_code_boxes(&cell.spans, t))
        .text_decorations(rune_decorations(&cell.spans))
        .selectable(true)
        .selection_color(selection_fill(t))
        .px(CELL_PAD_X)
        .py(CELL_PAD_Y)
        .border_sides(border, t.card_border);
    if slot.header { style.fill(t.bg) } else { style }
}

/// Maximum width of the readable page column, in points.
const PAGE_WIDTH: f32 = 800.0;
/// Page column horizontal padding, in points.
const PAGE_PAD_X: f32 = 24.0;
/// Page column vertical padding, in points.
const PAGE_PAD_Y: f32 = 16.0;
/// Vertical gap between display items, in points.
const ITEM_GAP: f32 = 6.0;
/// Height of an item not drawn yet, in points at the default zoom. Once drawn, its measured height
/// replaces this estimate, so it only sets the scroll height until the reader gets there.
const ESTIMATED_ITEM_HEIGHT: f32 = 40.0;
/// How much one nesting level indents, in points.
const INDENT: f32 = 20.0;
/// Table cell horizontal padding, in points.
const CELL_PAD_X: f32 = 10.0;
/// Table cell vertical padding, in points.
const CELL_PAD_Y: f32 = 6.0;
/// Code box horizontal padding, in points.
const CODE_PAD_X: f32 = 12.0;
/// Code box vertical padding, in points.
const CODE_PAD_Y: f32 = 10.0;
/// Width of card borders and table grid lines, in points.
const BORDER_WIDTH: f32 = 1.0;
/// Corner radius shared by the table and code boxes, in points.
const CARD_RADIUS: f32 = 6.0;
/// Inline code chip horizontal padding, in points.
const INLINE_CODE_PAD_X: f32 = 4.0;
/// Inline code chip vertical padding, in points.
const INLINE_CODE_PAD_Y: f32 = 1.0;
/// Inline code chip corner radius, in points.
const INLINE_CODE_RADIUS: f32 = 4.0;
/// Font scale change per Ctrl + wheel notch: a small 5% step.
const FONT_ZOOM_STEP: f32 = 0.05;
/// Smallest text zoom, in steps: 50%.
const MIN_FONT_ZOOM_STEPS: i32 = -10;
/// Largest text zoom, in steps: 300%.
const MAX_FONT_ZOOM_STEPS: i32 = 40;
/// Pixel-precise scroll points that count as one wheel notch for text zoom.
const WHEEL_NOTCH_POINTS: f32 = 40.0;
/// Pixel-precise magnify delta (`dy / 200`) equivalent to one wheel notch.
const WHEEL_NOTCH_MAGNIFY_DELTA: f32 = 0.2;
/// Width of the left file panel, in points.
const PANEL_WIDTH: f32 = 220.0;
/// Horizontal padding inside the panel and its toolbar, in points.
const PANEL_PAD_X: f32 = 10.0;
/// Vertical padding inside the panel and its toolbar, in points.
const PANEL_PAD_Y: f32 = 8.0;
/// Gap between panel toolbar controls and between file list rows, in points.
const PANEL_GAP: f32 = 6.0;
/// Side of a square icon button, in points.
const ICON_BUTTON: f32 = 26.0;
/// Side of the glyph drawn inside an icon button, in points.
const ICON_SIZE: f32 = 15.0;
/// Corner radius shared by the panel buttons and file rows, in points.
const PANEL_RADIUS: f32 = 5.0;
/// Width of the document's scroll track, which holds the scroll thumb, in points.
const SCROLL_BAR_WIDTH: f32 = 10.0;
/// Opacity of the selection highlight in the document, over the text color.
const SELECTION_ALPHA: f32 = 0.16;
/// The item menu's Close entry, which closes the file the menu was opened on.
const CLOSE_FILE: &str = "close-file";
/// Font of the file names in the panel: smaller than the body text, so long names fit.
const PANEL_ITEM_FONT: tok::TextStyle = tok::TextStyle::new(12.0, 400.0);
/// Width of the fade at the end of a file name that is too long for the row, in points.
const PANEL_FADE: f32 = 16.0;
/// Space between a file row's name and the row's left and right edges, in points.
const ITEM_PAD_X: f32 = 8.0;
/// Space between a file row's name and the row's top and bottom edges, in points.
const ITEM_PAD_Y: f32 = 4.0;
/// Corner radius of a file row, in points: smaller than the panel's buttons.
const ITEM_RADIUS: f32 = 3.0;
/// Shortest scroll thumb, in points, so it stays easy to grab on a long document.
const SCROLL_THUMB_MIN: f32 = 32.0;
/// Width of the settings dialog, in points.
const SETTINGS_WIDTH: f32 = 320.0;
/// Inner padding of the settings dialog, in points.
const SETTINGS_PAD: f32 = 18.0;
/// Space between the dialog's title row and its groups, in points.
const SETTINGS_GAP: f32 = 14.0;
/// Space between a group's title and its choices, in points.
const SETTINGS_GROUP_GAP: f32 = 8.0;
/// Corner radius of the settings dialog, in points.
const SETTINGS_RADIUS: f32 = 10.0;
/// Space between the choices in a row, in points.
const CHOICE_GAP: f32 = 8.0;
/// Height of a text choice in the settings dialog, in points.
const CHOICE_HEIGHT: f32 = 30.0;
/// Diameter of an accent swatch, in points.
const SWATCH_SIZE: f32 = 26.0;
/// Width of the ring around the chosen accent swatch, in points.
const SWATCH_RING: f32 = 2.0;
/// Opacity of the black scrim behind the settings dialog.
const SCRIM_ALPHA: f32 = 0.45;

/// Opens a file: a folder.
static ICON_OPEN: Icon = Icon {
    name: "nagira-open",
    view: 16.0,
    body: r#"<path d="M2.25 4.25C2.25 3.7 2.7 3.25 3.25 3.25H6.25L7.5 4.75H12.75C13.3 4.75 13.75 5.2 13.75 5.75V11.75C13.75 12.3 13.3 12.75 12.75 12.75H3.25C2.7 12.75 2.25 12.3 2.25 11.75Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none"/>"#,
};
/// Closes a file: an X.
static ICON_CLOSE: Icon = Icon {
    name: "nagira-close",
    view: 16.0,
    body: r#"<path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};
/// Opens the settings: a gear.
static ICON_SETTINGS: Icon = Icon {
    name: "nagira-settings",
    view: 24.0,
    body: r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="12" cy="12" r="3" stroke="currentColor" stroke-width="2" fill="none"/>"#,
};
/// Collapses the panel: a left chevron.
static ICON_CHEVRON_LEFT: Icon = Icon {
    name: "nagira-chevron-left",
    view: 16.0,
    body: r#"<path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
/// Expands the panel: a right chevron.
static ICON_CHEVRON_RIGHT: Icon = Icon {
    name: "nagira-chevron-right",
    view: 16.0,
    body: r#"<path d="M6 3.5L10.5 8L6 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Rune's theme with Nagira's washed-out white text in dark mode.
fn theme(dark: bool) -> tok::Theme {
    let mut t = tok::theme(dark);
    if dark {
        t.text = dark_text();
    }
    t
}

/// Dark-mode text color, matched to the reference app's softened white.
fn dark_text() -> rune::Color {
    rune::Color::srgb(0xbb_be_bf)
}

/// Font stack for body, heading, and table text; code stays monospace.
const UI_FONT_FAMILY: tok::Family = tok::Family::Named(
    "-apple-system, BlinkMacSystemFont, 'Segoe WPC', 'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif",
);
/// Line height multiple: Rune's 1.25 default plus 0.20 extra spacing.
const UI_LINE_HEIGHT: f32 = 1.45;
/// Weight for headings and table headers.
const BOLD_WEIGHT: f32 = 600.0;
/// Table header font size in points at 100% zoom.
const TABLE_HEAD_SIZE: f32 = 13.0;
/// Line height in points for a font size.
const fn line_height(size: f32) -> f32 {
    size * UI_LINE_HEIGHT
}

/// A text style at `scale`, keeping the shared line-height ratio.
fn text_style(size: f32, weight: f32, family: tok::Family, scale: f32) -> tok::TextStyle {
    let size = size * scale;
    tok::TextStyle::new(size, weight)
        .family(family)
        .lh(line_height(size))
}

/// Body typography at a font scale.
fn body_font(scale: f32) -> tok::TextStyle {
    text_style(type_::BODY.size, type_::BODY.weight, UI_FONT_FAMILY, scale)
}

/// Header cell typography at a font scale.
fn table_head_font(scale: f32) -> tok::TextStyle {
    text_style(TABLE_HEAD_SIZE, BOLD_WEIGHT, UI_FONT_FAMILY, scale)
}

/// Code block typography at a font scale.
fn code_font(scale: f32) -> tok::TextStyle {
    text_style(
        type_::BODY.size,
        type_::BODY.weight,
        tok::Family::Mono,
        scale,
    )
}

/// Heading size in points at 100% zoom.
fn heading_size(level: u8) -> f32 {
    match level {
        1 => 28.0,
        2 => 23.0,
        3 => 19.0,
        4 => 16.5,
        5 => 14.5,
        _ => type_::BODY.size,
    }
}

/// The font of a row's role at a font scale: heading sizes per level and body.
fn font(role: Role, scale: f32) -> tok::TextStyle {
    match role {
        Role::Heading(level) => text_style(heading_size(level), BOLD_WEIGHT, UI_FONT_FAMILY, scale),
        _ => body_font(scale),
    }
}

/// Maps a table column's alignment to Rune's horizontal text alignment.
fn rune_align(alignment: ColumnAlign) -> Align {
    match alignment {
        ColumnAlign::Left => Align::Start,
        ColumnAlign::Center => Align::Center,
        ColumnAlign::Right => Align::End,
    }
}

/// Maps the display spans to Rune's decoration spans.
fn rune_spans(spans: &[Span], link: rune::Color) -> Vec<rune::Span> {
    spans
        .iter()
        .map(|span| {
            let mut s = rune::Span::new(span.range.start as usize, span.range.end as usize);
            s = match span.style {
                Style::Strong => s.bold(),
                Style::Emphasis => s.italic(),
                Style::Code => s.mono(),
                Style::Link => s.color(link),
                Style::Strikethrough => s,
            };
            s
        })
        .collect()
}

/// Maps inline code spans to padded, bordered chips matching the code block cards.
fn rune_code_boxes<'a>(
    spans: &'a [Span],
    t: &tok::Theme,
) -> impl Iterator<Item = (std::ops::Range<usize>, SpanBox)> + 'a {
    let chip = SpanBox::new()
        .bg(t.card)
        .border(t.card_border, BORDER_WIDTH)
        .pad_x(INLINE_CODE_PAD_X, INLINE_CODE_PAD_X)
        .pad_y(INLINE_CODE_PAD_Y, INLINE_CODE_PAD_Y)
        .radius(INLINE_CODE_RADIUS);
    spans
        .iter()
        .filter(|span| span.style == Style::Code)
        .map(move |span| (span.range.start as usize..span.range.end as usize, chip))
}

/// Maps strikethrough spans to Rune's text decorations.
fn rune_decorations(spans: &[Span]) -> impl Iterator<Item = rune::TextDecoration> + '_ {
    spans
        .iter()
        .filter(|span| span.style == Style::Strikethrough)
        .map(|span| {
            rune::TextDecoration::new(
                span.range.start as usize..span.range.end as usize,
                rune::DecorationLine::Strikethrough,
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_markdown::parse;
    use rune::{Env, Key, KeyEvent, Mods, PopupEntry, Runtime};
    use std::fs;
    use std::thread;
    use std::time::{Duration, Instant};

    fn state_of(markdown: &str) -> State {
        State::new(nagira_render::items(&parse(markdown)))
    }

    pub(super) fn env() -> Env {
        Env {
            system_dark: false,
            scale: 2.0,
        }
    }

    #[test]
    fn the_view_builds_and_frames_a_document() {
        let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        assert!(rt.find("doc").is_some());
    }

    #[test]
    fn an_empty_document_still_frames() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
    }

    #[test]
    fn a_table_renders_as_an_aligned_grid_with_header_and_body_cells() {
        let markdown = "| Name | Score | Note |\n| :--- | :---: | ---: |\n| alpha | 1 | first |\n| beta | 20 | second |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let table = elements
            .iter()
            .find(|e| e.role == "table")
            .expect("a table element");
        let headers: Vec<_> = elements
            .iter()
            .filter(|e| e.role == "columnheader")
            .collect();
        let cells: Vec<_> = elements.iter().filter(|e| e.role == "cell").collect();
        assert_eq!(
            headers
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>(),
            ["Name", "Score", "Note"]
        );
        assert_eq!(cells.len(), 6);
        // Headers are bold; body cells are regular.
        for header in &headers {
            let style = header.text_style.as_ref().expect("header text style");
            assert_eq!(style.weight, 600.0);
        }
        for cell in &cells {
            let style = cell.text_style.as_ref().expect("cell text style");
            assert_eq!(style.weight, 400.0);
        }
        // Every cell lies inside the table, and columns share left edges and widths.
        for cell in headers.iter().chain(cells.iter()) {
            assert!(cell.rect[0] >= table.rect[0], "cell left of table");
            assert!(
                cell.rect[0] + cell.rect[2] <= table.rect[0] + table.rect[2],
                "cell right of table"
            );
        }
        let by_text = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref() == Some(text))
                .unwrap_or_else(|| panic!("missing cell {text}"))
        };
        for (top, bottom) in [("Name", "alpha"), ("Score", "1"), ("Note", "first")] {
            let a = by_text(top).rect;
            let b = by_text(bottom).rect;
            assert_eq!(a[0], b[0], "column left edges align: {top} / {bottom}");
            assert_eq!(a[2], b[2], "column widths align: {top} / {bottom}");
            assert!(a[1] < b[1], "body row sits below the header: {top}");
        }
        // Cells in the same row share a top edge and height.
        let name = by_text("Name").rect;
        let score = by_text("Score").rect;
        let note = by_text("Note").rect;
        assert_eq!(name[1], score[1]);
        assert_eq!(name[1], note[1]);
        assert_eq!(name[3], score[3]);
        assert_eq!(name[3], note[3]);
    }

    #[test]
    fn the_document_column_stays_at_page_width_and_centers_in_a_wide_window() {
        let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (1600.0, 800.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let rect_of = |key: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };
        let doc = rect_of("doc");
        let area = rect_of("doc-area");
        assert!(
            (doc[2] - PAGE_WIDTH).abs() <= 0.5,
            "doc width {} should be {PAGE_WIDTH}",
            doc[2]
        );
        let left = doc[0] - area[0];
        let right = area[0] + area[2] - (doc[0] + doc[2]);
        assert!(
            (left - right).abs() <= 0.5,
            "page margins {left} and {right} should match"
        );
    }

    #[test]
    fn long_table_cell_text_wraps_inside_the_page_instead_of_widening_the_table() {
        let markdown = "| Short | Long | Number |\n| --- | :--- | ---: |\n| a | This is a long cell with many words that should wrap onto several lines inside its column instead of pushing the table off the side of the window. | 123 |\n| b | short | 4 |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (480.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let doc = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("doc"))
            .expect("doc column");
        let table = elements
            .iter()
            .find(|e| e.role == "table")
            .expect("a table element");
        assert!(
            table.rect[0] + table.rect[2] <= doc.rect[0] + doc.rect[2] + 0.5,
            "table extends past the document column"
        );
        let header = elements
            .iter()
            .find(|e| e.role == "columnheader")
            .expect("a header cell");
        let long = elements
            .iter()
            .find(|e| {
                e.role == "cell" && e.text.as_deref().is_some_and(|t| t.starts_with("This is"))
            })
            .expect("the long cell");
        assert!(
            long.rect[3] > header.rect[3],
            "wrapped cell height {} should exceed one line {}",
            long.rect[3],
            header.rect[3]
        );
        assert!(
            long.rect[0] + long.rect[2] <= table.rect[0] + table.rect[2] + 0.5,
            "wrapped cell spills past the table"
        );
    }

    #[test]
    fn code_blocks_render_in_a_bordered_box_and_wrap_long_lines() {
        let markdown = "```rust\nfn main() { println!(\"a long line of code that has to wrap inside the box instead of spilling past its border\"); }\n```\n";
        let mut rt = Runtime::new(state_of(markdown), view, (400.0, 300.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let theme = tok::theme(false);
        let code = elements
            .iter()
            .find(|e| e.role == "code")
            .expect("code box");
        let text = elements
            .iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("fn main")))
            .expect("code text");
        assert_eq!(code.fill, theme.card);
        assert_eq!(code.border_color, Some(theme.card_border));
        assert!(code.radius > 0.0, "code box should have rounded corners");
        assert!(
            code.inset[0] > 0.0 && code.inset[1] > 0.0,
            "code box padding"
        );
        assert!(text.wrap, "code text should wrap");
        assert!(text.rect[0] >= code.rect[0] + code.inset[0] - 0.5);
        assert!(text.rect[1] >= code.rect[1] + code.inset[1] - 0.5);
        assert!(
            text.rect[0] + text.rect[2] <= code.rect[0] + code.rect[2] + 0.5,
            "code text spills past its box"
        );
        let line_height = text
            .text_style
            .as_ref()
            .expect("code text style")
            .line_height;
        assert!(
            text.rect[3] > line_height * 1.5,
            "wrapped code height {} should span several lines of {}",
            text.rect[3],
            line_height
        );
        assert_eq!(text.text_color, Some(theme.text));
    }

    #[test]
    fn soft_line_breaks_in_prose_reflow_on_one_line() {
        let markdown = "one\ntwo\nthree\n\n- item\n  wrapped\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let find = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref() == Some(text))
                .unwrap_or_else(|| panic!("missing text {text}"))
        };
        for text in ["one two three", "• item wrapped"] {
            let paragraph = find(text);
            let height = paragraph
                .text_style
                .as_ref()
                .expect("text style")
                .line_height;
            assert!(
                paragraph.rect[3] <= height * 1.5,
                "{text}: wrapped text should fit one line, height {} vs line {height}",
                paragraph.rect[3]
            );
        }
    }

    #[test]
    fn inline_code_renders_as_monospace_chips_in_rows_and_table_cells() {
        let markdown = "Use `inline` now.\n\n| Name |\n| --- |\n| `cell` |\n";
        let close = |a: rune::Color, b: rune::Color| {
            let (a, b) = (a.premul_srgb(1.0), b.premul_srgb(1.0));
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
        };
        assert_ne!(
            theme(false).card,
            theme(true).card,
            "light and dark card fills differ"
        );

        for dark in [false, true] {
            let mut rt = Runtime::new(
                state_of(markdown),
                view,
                (600.0, 400.0),
                Env {
                    system_dark: dark,
                    scale: 2.0,
                },
            );
            rt.frame(0.0);
            let t = theme(dark);
            let elements = rt.elements();
            let paragraph = elements
                .iter()
                .position(|e| e.text.as_deref() == Some("Use inline now."))
                .expect("paragraph text");
            let cell = elements
                .iter()
                .position(|e| e.role == "cell" && e.text.as_deref() == Some("cell"))
                .expect("table cell");

            let snapshot = rt.frame_snapshot(0.0).snapshot;
            let commands = &snapshot.commands;
            for (kind, index, code) in [("paragraph", paragraph, 4..10), ("cell", cell, 0..4)] {
                let runs: Vec<_> = commands
                    .iter()
                    .filter_map(|cmd| match cmd {
                        rune::PaintCommand::Text(run)
                            if run.element_index == Some(index)
                                && run.bytes.start < code.end
                                && code.start < run.bytes.end =>
                        {
                            Some(run)
                        }
                        _ => None,
                    })
                    .collect();
                assert!(!runs.is_empty(), "{kind}: no shaped runs over inline code");
                for run in &runs {
                    assert_eq!(
                        run.style.family,
                        tok::Family::Mono,
                        "{kind}: inline code must be monospace"
                    );
                }

                let chip = commands
                    .iter()
                    .find_map(|cmd| match cmd {
                        rune::PaintCommand::Fill {
                            element_index: Some(idx),
                            role,
                            shape,
                            color,
                            text_bytes: Some(bytes),
                            ..
                        } if *idx == index
                            && *role == "span_background"
                            && *bytes == code
                            && close(*color, t.card) =>
                        {
                            Some(*shape)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{kind}: missing inline code background"));
                assert!(
                    chip.radii
                        .iter()
                        .all(|r| (r - INLINE_CODE_RADIUS).abs() < 1e-3),
                    "{kind}: chip radii {:?} should be {INLINE_CODE_RADIUS}",
                    chip.radii
                );
                let bordered = commands.iter().any(|cmd| match cmd {
                    rune::PaintCommand::Border {
                        element_index: Some(idx),
                        shape,
                        widths,
                        color,
                        ..
                    } => {
                        *idx == index
                            && *shape == chip
                            && close(*color, t.card_border)
                            && widths.iter().all(|w| (w - BORDER_WIDTH).abs() < 1e-3)
                    }
                    _ => false,
                });
                assert!(bordered, "{kind}: missing inline code border");
            }
        }
    }

    #[test]
    fn theme_follows_the_system_dark_setting() {
        let markdown = "body\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let light = theme(false);
        let dark = theme(true);
        let assert_theme = |elements: &[rune::ElementInfo], t: &tok::Theme| {
            let app = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("app"))
                .expect("app root");
            let body = elements
                .iter()
                .find(|e| e.text.as_deref() == Some("body"))
                .expect("body text");
            let code = elements
                .iter()
                .find(|e| e.role == "code")
                .expect("code box");
            let table = elements.iter().find(|e| e.role == "table").expect("table");
            assert_eq!(app.fill, t.bg, "window background");
            assert_eq!(body.text_color, Some(t.text), "body text color");
            assert_eq!(code.fill, t.card, "code box fill");
            assert_eq!(code.border_color, Some(t.card_border), "code box border");
            assert_eq!(table.fill, t.card, "table fill");
        };
        let elements = rt.elements();
        assert_theme(&elements, &light);
        rt.set_system_dark(true);
        settle(&mut rt);
        let elements = rt.elements();
        assert_theme(&elements, &dark);
        rt.set_system_dark(false);
        settle(&mut rt);
        let elements = rt.elements();
        assert_theme(&elements, &light);
    }

    #[test]
    fn ui_text_uses_the_requested_font_stack_and_code_stays_monospace() {
        let expected = tok::Family::Named(
            "-apple-system, BlinkMacSystemFont, 'Segoe WPC', 'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif",
        );
        assert_eq!(UI_FONT_FAMILY, expected);
        assert_eq!(body_font(1.0).family, expected);
        assert_eq!(table_head_font(1.0).family, expected);
        for level in 1..=6 {
            assert_eq!(
                font(Role::Heading(level), 1.0).family,
                expected,
                "heading {level}"
            );
        }
        assert_eq!(font(Role::Paragraph, 1.0).family, expected);
        assert_eq!(
            code_font(1.0).family,
            tok::Family::Mono,
            "code stays monospace"
        );
    }

    #[test]
    fn dark_text_matches_the_washed_out_reference_color() {
        assert_eq!(dark_text(), rune::Color::srgb_u8(187, 190, 191));
        assert_eq!(theme(true).text, dark_text(), "dark theme text");
        assert_eq!(
            theme(false).text,
            tok::theme(false).text,
            "light theme text is unchanged"
        );
        let markdown = "# Title\n\nbody\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
        let mut rt = Runtime::new(
            state_of(markdown),
            view,
            (600.0, 400.0),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        rt.frame(0.0);
        let elements = rt.elements();
        let text_color = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .text_color
        };
        for text in ["Title", "body", "code", "a", "1"] {
            assert_eq!(text_color(text), Some(dark_text()), "dark text {text}");
        }
    }

    #[test]
    fn ui_text_line_height_adds_extra_spacing_over_rune_default() {
        let ratio = |style: tok::TextStyle| style.line_height / style.size;
        for scale in [0.5, 1.0, 1.5, 3.0] {
            assert!((ratio(body_font(scale)) - 1.45).abs() < 1e-4, "body");
            assert!(
                (ratio(table_head_font(scale)) - 1.45).abs() < 1e-4,
                "table head"
            );
            assert!((ratio(code_font(scale)) - 1.45).abs() < 1e-4, "code");
            for level in 1..=6 {
                let style = font(Role::Heading(level), scale);
                assert!(
                    (ratio(style) - 1.45).abs() < 1e-4,
                    "heading {level}: {}",
                    ratio(style)
                );
            }
            assert!(
                (ratio(font(Role::Paragraph, scale)) - 1.45).abs() < 1e-4,
                "paragraph"
            );
        }

        let markdown = "# Title\n\nbody\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let line_height_of = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .text_style
                .as_ref()
                .unwrap_or_else(|| panic!("missing style for {text}"))
                .line_height
        };
        for (text, expected) in [
            ("Title", 28.0 * 1.45),
            ("body", 13.0 * 1.45),
            ("code", 13.0 * 1.45),
            ("a", 13.0 * 1.45),
            ("1", 13.0 * 1.45),
        ] {
            let actual = line_height_of(text);
            assert!(
                (actual - expected).abs() < 0.01,
                "{text}: line height {actual} should be {expected}"
            );
        }
    }

    const ZOOM_MARKDOWN: &str =
        "# Heading\n\nbody\n\n```\ncode\n```\n\n| Header | Value |\n| --- | --- |\n| cell | 42 |\n";

    fn zoom_runtime() -> Runtime<State> {
        let mut rt = Runtime::new(state_of(ZOOM_MARKDOWN), view, (600.0, 600.0), env());
        rt.frame(0.0);
        rt.pointer_move(200.0, 100.0);
        rt
    }

    fn sizes(rt: &Runtime<State>) -> Vec<(f32, f32)> {
        let elements = rt.elements();
        ["Heading", "body", "code", "Header", "cell", "42"]
            .iter()
            .map(|text| {
                let style = elements
                    .iter()
                    .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(*text)))
                    .unwrap_or_else(|| panic!("missing text {text}"))
                    .text_style
                    .as_ref()
                    .unwrap_or_else(|| panic!("missing style for {text}"));
                (style.size, style.line_height)
            })
            .collect()
    }

    fn assert_scaled(actual: &[(f32, f32)], base: &[(f32, f32)], scale: f32) {
        for ((size, line), (base_size, base_line)) in actual.iter().zip(base) {
            let expected = base_size * scale;
            assert!(
                (size - expected).abs() < 1e-3,
                "font size {size} should be {expected}"
            );
            let expected_line = base_line * scale;
            assert!(
                (line - expected_line).abs() < 1e-3,
                "line height {line} should be {expected_line}"
            );
        }
    }

    #[test]
    fn ctrl_wheel_magnification_zooms_all_text_in_five_percent_steps() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        for (size, _) in &base {
            assert!(*size == 13.0 || *size == 28.0, "base size {size}");
        }
        rt.magnify_event(
            MagnifyEvent::new(0.2)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(1.0)),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.05);
        rt.magnify_event(
            MagnifyEvent::new(-1.0 / 6.0)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(-1.0)),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
        assert_eq!(rt.state.font_steps, 0);
    }

    #[test]
    fn ctrl_wheel_events_zoom_when_they_arrive_as_plain_wheel() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        rt.wheel_event(
            WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl)
                .precise(true),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.05);
        rt.wheel_event(
            WheelEvent::new(0.0, -WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl)
                .ticks(Some(-1.0)),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);

        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            ..Mods::default()
        };
        rt.wheel_event(
            WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl_alt)
                .precise(true),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
    }

    #[test]
    fn plain_wheel_scrolls_and_ctrl_wheel_anchors_the_viewport_center() {
        let markdown = format!(
            "{ZOOM_MARKDOWN}\n{}",
            (0..80)
                .map(|i| format!("line {i}\n\n"))
                .collect::<Vec<_>>()
                .concat()
        );
        let state = State::new(nagira_render::items(&parse(&markdown)));
        let mut rt = Runtime::new(state, view, (480.0, 240.0), env());
        rt.frame(0.0);
        settle(&mut rt);
        let (x, y) = rt.find("doc").expect("doc viewport");
        rt.pointer_move(x, y);
        // A plain wheel scrolls the document.
        let before = rt.state.scroll_y;
        rt.wheel_event(WheelEvent::new(0.0, -120.0).at(x, y).precise(true));
        settle(&mut rt);
        assert!(
            (rt.state.scroll_y - before).abs() > 1.0,
            "plain wheel should scroll: {before} -> {}",
            rt.state.scroll_y
        );
        // Ctrl+wheel zooms and keeps the viewport center anchored, so the text in the middle of
        // the screen stays put: the scroll offset grows by `r * scroll + (r - 1) * h / 2`.
        let scroll_before = rt.state.scroll_y;
        let viewport_h = rt.state.viewport_h;
        let before_zoom = sizes(&rt);
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        rt.wheel_event(
            WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
                .at(x, y)
                .mods(ctrl)
                .precise(true),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &before_zoom, 1.05);
        let r = 1.0 + FONT_ZOOM_STEP;
        let expected = r * scroll_before + (r - 1.0) * viewport_h / 2.0;
        assert!(
            (rt.state.scroll_y - expected).abs() < 1.0,
            "Ctrl+wheel should anchor the viewport center: {} -> {} (expected {expected})",
            scroll_before,
            rt.state.scroll_y
        );
    }

    #[test]
    fn pixel_precise_ctrl_scroll_accumulates_into_small_steps() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        let scroll = |rt: &mut Runtime<State>, delta: f32| {
            rt.magnify_event(MagnifyEvent::new(delta).at(200.0, 100.0).wheel(true));
        };
        for _ in 0..3 {
            scroll(&mut rt, 0.05);
        }
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
        scroll(&mut rt, 0.05);
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.05);
        for _ in 0..4 {
            scroll(&mut rt, -0.05);
        }
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
    }

    #[test]
    fn font_zoom_clamps_to_its_limits() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        let notch = |rt: &mut Runtime<State>, ticks: f32| {
            rt.magnify_event(
                MagnifyEvent::new(0.2)
                    .at(200.0, 100.0)
                    .wheel(true)
                    .ticks(Some(ticks)),
            );
        };
        notch(&mut rt, 100.0);
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, MAX_FONT_ZOOM_STEPS);
        assert_scaled(&sizes(&rt), &base, 3.0);
        notch(&mut rt, -100.0);
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, MIN_FONT_ZOOM_STEPS);
        assert_scaled(&sizes(&rt), &base, 0.5);
        notch(&mut rt, -MIN_FONT_ZOOM_STEPS as f32);
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, 0);
        assert_scaled(&sizes(&rt), &base, 1.0);
    }

    pub(super) fn fixture() -> PathBuf {
        open_files::resolve(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md"),
        )
    }

    fn has_text(rt: &Runtime<State>, text: &str) -> bool {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(text))
    }

    #[test]
    fn a_dropped_file_opens_it_and_names_the_window() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
        assert_eq!(rt.window_title(), None, "no title before anything opens");
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(
            has_text(&rt, "Nagira sample"),
            "the dropped file is rendered"
        );
        assert_eq!(
            rt.window_title(),
            Some(format!("Nagira — {}", fixture().display()).as_str()),
            "the title names the dropped file"
        );
    }

    #[test]
    fn a_dropped_file_replaces_the_open_document() {
        let mut rt = Runtime::new(
            state_of("# Zebra title\n\nzebra body\n"),
            view,
            (480.0, 320.0),
            env(),
        );
        rt.frame(0.0);
        assert!(has_text(&rt, "Zebra title"));
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(
            has_text(&rt, "Nagira sample"),
            "the dropped file replaces the document"
        );
        assert!(!has_text(&rt, "Zebra title"), "the old document is gone");
    }

    #[test]
    fn a_failed_drop_keeps_the_current_document_and_title() {
        let mut rt = Runtime::new(state_of("# Zebra title\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.drop_files(
            vec![PathBuf::from("does/not/exist.md")],
            Some((200.0, 100.0)),
        );
        settle(&mut rt);
        assert!(
            has_text(&rt, "Zebra title"),
            "a failed load keeps the document"
        );
        assert_eq!(rt.window_title(), None, "a failed load keeps the title");
    }

    #[test]
    fn several_dropped_files_open_the_first_one() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.drop_files(
            vec![fixture(), PathBuf::from("does/not/exist.md")],
            Some((200.0, 100.0)),
        );
        settle(&mut rt);
        assert!(has_text(&rt, "Nagira sample"), "the first file opens");
        assert_eq!(
            rt.window_title(),
            Some(format!("Nagira — {}", fixture().display()).as_str())
        );
    }

    #[test]
    fn an_empty_drop_changes_nothing() {
        let mut rt = Runtime::new(state_of("# Zebra title\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(has_text(&rt, "Zebra title"));
        assert_eq!(rt.window_title(), None);
    }

    #[test]
    fn a_drop_keeps_the_text_zoom() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.magnify_event(
            MagnifyEvent::new(0.2)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(1.0)),
        );
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, 1);
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, 1, "the zoom survives the drop");
        let size_of = |text: &str| {
            rt.elements()
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .text_style
                .as_ref()
                .unwrap_or_else(|| panic!("missing style for {text}"))
                .size
        };
        assert!(
            (size_of("Nagira sample") - 28.0 * 1.05).abs() < 1e-3,
            "heading zooms with the text"
        );
        assert!(
            (size_of("A paragraph") - 13.0 * 1.05).abs() < 1e-3,
            "body zooms with the text"
        );
    }

    #[test]
    fn a_drop_starts_the_new_document_at_the_top() {
        let long = format!(
            "# Head\n\n{}",
            (0..200)
                .map(|i| format!("line {i}\n\n"))
                .collect::<Vec<_>>()
                .concat()
        );
        let mut rt = Runtime::new(state_of(&long), view, (480.0, 240.0), env());
        rt.frame(0.0);
        settle(&mut rt);
        let (x, y) = rt.find("doc").expect("doc viewport");
        rt.pointer_move(x, y);
        for _ in 0..10 {
            rt.wheel_event(WheelEvent::new(0.0, -120.0).at(x, y).precise(true));
            settle(&mut rt);
        }
        assert!(rt.state.scroll_y > 0.0, "the old document is scrolled down");
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(
            rt.state.scroll_y <= 0.0,
            "the new document starts at its top"
        );
    }

    #[test]
    fn only_the_rows_near_the_viewport_are_built() {
        let mut rt = Runtime::new(state_of(&long_document(2000)), view, (480.0, 240.0), env());
        rt.frame(0.0);
        settle(&mut rt);
        let built = built_paragraphs(&rt);
        assert!(
            built.len() < 100,
            "{} of 2000 rows built at the top",
            built.len()
        );
        assert!(built.iter().any(|t| t.starts_with("Paragraph 0 ")));

        rt.update(|_, tx| tx.scroll_to_y("doc", 1e6));
        rt.frame(0.0);
        let built = built_paragraphs(&rt);
        assert!(
            built.len() < 100,
            "{} of 2000 rows built at the end",
            built.len()
        );
        assert!(built.iter().any(|t| t.starts_with("Paragraph 1999 ")));
        assert!(!built.iter().any(|t| t.starts_with("Paragraph 0 ")));
    }

    #[test]
    fn select_all_covers_rows_that_are_not_built() {
        let mut rt = Runtime::new(state_of(&long_document(2000)), view, (480.0, 240.0), env());
        rt.frame(0.0);
        settle(&mut rt);
        rt.update(|_, tx| tx.select_all_text("doc"));
        settle(&mut rt);
        let selected = rt.selected_text().expect("the document is selected");
        assert!(selected.contains("Paragraph 0 "));
        assert!(selected.contains("Paragraph 1999 "));
    }

    fn built_paragraphs(rt: &Runtime<State>) -> Vec<String> {
        rt.elements()
            .iter()
            .filter_map(|e| e.text.clone())
            .filter(|t| t.starts_with("Paragraph "))
            .collect()
    }

    fn second() -> PathBuf {
        open_files::resolve(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/notes.md"),
        )
    }

    pub(super) fn click(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(rt);
    }

    /// Closes a listed file through its item menu: a right press on its row, then Close.
    fn close_from_menu(rt: &mut Runtime<State>, row: &str) {
        let (x, y) = rt.find(row).unwrap_or_else(|| panic!("missing {row}"));
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.frame(0.0);
        rt.secondary_up(x, y);
        rt.frame(0.0);
        rt.resolve_popup(Some(CLOSE_FILE))
            .expect("the item menu offers Close");
        settle(rt);
    }

    #[test]
    fn a_right_press_on_a_file_offers_close() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        settle(&mut rt);
        let (x, y) = rt.find("file-0").expect("the file row");
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.frame(0.0);
        rt.secondary_up(x, y);
        rt.frame(0.0);
        let menu = rt.popup_menu().expect("right press opens the item menu");
        let ids: Vec<&str> = menu
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                PopupEntry::Item(item) => Some(item.id()),
                _ => None,
            })
            .collect();
        assert_eq!(ids, [CLOSE_FILE]);
    }

    #[test]
    fn a_long_file_name_stays_on_one_line() {
        let long = scratch_copy(
            "a-file-name-much-too-long-for-the-panel-row-so-it-must-not-wrap-onto-a-second-line",
        );
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![long], Some((400.0, 300.0)));
        settle(&mut rt);
        let label = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("file-name-0"))
            .expect("the file name")
            .rect;
        assert!(
            label[3] < PANEL_ITEM_FONT.size * 2.0,
            "a name that wraps would be two lines tall: {label:?}"
        );
    }

    fn panel_files(rt: &Runtime<State>) -> Vec<String> {
        rt.elements()
            .iter()
            .filter_map(|e| e.text.clone())
            .filter(|t| Path::new(t).extension().is_some_and(|ext| ext == "md"))
            .collect()
    }

    #[test]
    fn a_dropped_file_joins_the_list_and_is_shown() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        settle(&mut rt);
        assert_eq!(panel_files(&rt), ["sample.md"]);
        assert!(has_text(&rt, "Nagira sample"), "the file is shown");
        assert_eq!(rt.state.active, Some(0));
    }

    #[test]
    fn pressing_a_listed_file_shows_it() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        rt.drop_files(vec![second()], Some((400.0, 300.0)));
        settle(&mut rt);
        assert_eq!(panel_files(&rt), ["sample.md", "notes.md"]);
        assert_eq!(rt.state.active, Some(1), "the newest file is shown");

        click(&mut rt, "file-0");
        assert_eq!(rt.state.active, Some(0));
        assert!(has_text(&rt, "Nagira sample"));
        assert_eq!(
            rt.window_title(),
            Some(format!("Nagira — {}", fixture().display()).as_str())
        );
    }

    #[test]
    fn closing_a_file_removes_it_and_leaves_the_shown_one_alone() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        rt.drop_files(vec![second()], Some((400.0, 300.0)));
        settle(&mut rt);
        click(&mut rt, "file-0");
        assert_eq!(rt.state.active, Some(0));

        // Closing the file after the shown one doesn't change what's shown.
        close_from_menu(&mut rt, "file-1");
        assert_eq!(panel_files(&rt), ["sample.md"]);
        assert_eq!(rt.state.active, Some(0));
        assert!(has_text(&rt, "Nagira sample"));
    }

    #[test]
    fn closing_the_shown_file_shows_its_neighbour() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        rt.drop_files(vec![second()], Some((400.0, 300.0)));
        settle(&mut rt);
        close_from_menu(&mut rt, "file-1");
        assert_eq!(panel_files(&rt), ["sample.md"]);
        assert_eq!(rt.state.active, Some(0));
        assert!(has_text(&rt, "Nagira sample"), "the neighbour is shown");
    }

    #[test]
    fn closing_the_last_file_empties_the_document_and_the_title() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        settle(&mut rt);
        close_from_menu(&mut rt, "file-0");
        assert_eq!(panel_files(&rt).len(), 0);
        assert_eq!(rt.state.active, None);
        assert_eq!(rt.state.items.len(), 0);
        assert_eq!(
            rt.window_title(),
            Some("Nagira"),
            "the title drops to the app name"
        );
    }

    #[test]
    fn the_toggle_hides_and_shows_the_panel() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        assert!(rt.find("file-list").is_some(), "the panel starts open");
        click(&mut rt, "panel-toggle");
        assert!(rt.find("file-list").is_none(), "the panel hides");
        click(&mut rt, "panel-toggle");
        assert!(rt.find("file-list").is_some(), "the panel shows again");
    }

    #[test]
    fn the_open_button_asks_the_os_and_lists_the_answer() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 600.0), env());
        rt.frame(0.0);
        click(&mut rt, "open-button");
        assert!(
            rt.file_dialog().is_some(),
            "the open button asks for a file"
        );
        rt.resolve_file_dialog(None).unwrap();
        settle(&mut rt);
        assert!(
            panel_files(&rt).is_empty(),
            "a cancelled dialog changes nothing"
        );

        click(&mut rt, "open-button");
        rt.resolve_file_dialog(Some(fixture())).unwrap();
        settle(&mut rt);
        assert_eq!(panel_files(&rt), ["sample.md"]);
        assert!(has_text(&rt, "Nagira sample"));
    }

    /// A copy of the sample document in a folder unique to `name`, so a test can change it.
    pub(super) fn scratch_copy(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nagira-ui-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).expect("scratch folder");
        let file = dir.join("sample.md");
        fs::copy(fixture(), &file).expect("copy the sample");
        open_files::resolve(&file)
    }

    /// Saves `file` with new content until the watcher's reload of it is shown. The watch starts
    /// asynchronously, so each save is repeated a second later in case it landed before the watch.
    fn save_until_shown(s: &mut State, file: &Path) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut next_save = Instant::now();
        let mut n = 0;
        while !apply_pending(s) {
            assert!(Instant::now() < deadline, "the saved file was not shown");
            if Instant::now() >= next_save {
                n += 1;
                fs::write(file, format!("# Saved {n}\n\nFirst\n\nSecond\n")).expect("save");
                next_save = Instant::now() + Duration::from_secs(1);
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// State with `path` open, with no config folder, so nothing is saved or restored.
    pub(super) fn opened(path: &Path) -> State {
        startup(Some(path), None, None)
    }

    #[test]
    fn a_saved_file_is_shown_again() {
        let file = scratch_copy("saved");
        let mut s = opened(&file);
        let before = s.items.len();
        let wake: Waker = Arc::new(|| {});
        setup(&mut s, wake);
        save_until_shown(&mut s, &file);
        assert_ne!(s.items.len(), before);
        assert_eq!(s.items.len(), load_file(&file).expect("loads").items.len());
    }

    #[test]
    fn the_watch_follows_the_shown_file() {
        let first = scratch_copy("follows");
        let second_file = first.with_file_name("notes.md");
        fs::copy(second(), &second_file).expect("copy the second file");
        let mut rt = Runtime::new(opened(&first), view, (900.0, 600.0), env());
        rt.frame(0.0);
        let wake: Waker = Arc::new(|| {});
        setup(&mut rt.state, wake);
        rt.drop_files(vec![second_file.clone()], Some((400.0, 300.0)));
        settle(&mut rt);
        assert_eq!(rt.state.active, Some(1));
        save_until_shown(&mut rt.state, &second_file);
        assert_eq!(
            rt.state.items.len(),
            load_file(&second_file).expect("loads").items.len()
        );
    }

    #[test]
    fn a_reload_of_a_file_no_longer_shown_is_dropped() {
        let mut s = opened(&fixture());
        let before = s.items.len();
        *s.changes.lock().expect("not poisoned") = Some(Change::Read {
            path: second(),
            loaded: Loaded {
                text: String::new(),
                has_bom: false,
                items: Vec::new(),
            },
        });
        assert!(!apply_pending(&mut s));
        assert_eq!(s.items.len(), before);
        assert!(s.changes.lock().expect("not poisoned").is_none());
    }

    /// A config folder unique to `name`, emptied first.
    fn config_folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nagira-ui-config-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn saved_files_reopen_at_start_newest_present_one_shown_and_missing_ones_stay_listed() {
        let config = config_folder("restore");
        let gone = scratch_copy("gone-at-start");
        fs::remove_file(&gone).expect("remove");
        let saved = [
            OpenFile {
                path: fixture(),
                opened_at: 100,
            },
            OpenFile {
                path: gone.clone(),
                opened_at: 300,
            },
            OpenFile {
                path: second(),
                opened_at: 200,
            },
        ];
        open_files::save(&config.join(OPEN_FILES_FILE), &saved, PATHS).expect("saves");
        let s = startup(None, Some(&config), None);
        let paths: Vec<&Path> = s.files.iter().map(|l| l.file.path.as_path()).collect();
        assert_eq!(
            paths,
            [fixture().as_path(), gone.as_path(), second().as_path()]
        );
        assert!(s.files[1].missing, "a file that is gone stays, struck");
        assert!(!s.files[0].missing && !s.files[2].missing);
        assert_eq!(
            s.shown_path(),
            Some(second().as_path()),
            "the newest present file"
        );
        assert_ne!(s.items.len(), 0);
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn a_shown_file_that_is_gone_is_struck_and_back_when_it_returns() {
        let file = scratch_copy("struck-then-back");
        let mut s = opened(&file);
        fs::remove_file(&file).expect("remove");
        *s.changes.lock().expect("not poisoned") = Some(Change::Gone(file.clone()));
        assert!(apply_pending(&mut s), "the list must redraw");
        assert!(s.files[0].missing);
        assert!(!s.items.is_empty(), "the document stays on screen");
        fs::write(&file, "# Back\n").expect("write");
        *s.changes.lock().expect("not poisoned") = Some(Change::Read {
            path: file.clone(),
            loaded: load_file(&file).expect("loads"),
        });
        assert!(apply_pending(&mut s));
        assert!(!s.files[0].missing);
    }

    #[test]
    fn opening_and_closing_files_saves_the_list_with_open_times() {
        let config = config_folder("list");
        let mut rt = Runtime::new(
            State {
                config_dir: Some(config.clone()),
                ..State::default()
            },
            view,
            (900.0, 600.0),
            env(),
        );
        rt.frame(0.0);
        rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
        settle(&mut rt);
        let saved = open_files::load(&config.join(OPEN_FILES_FILE), PATHS).expect("loads");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].path, fixture());
        assert!(saved[0].opened_at > 0, "the open time is recorded");
        close_from_menu(&mut rt, "file-0");
        let saved = open_files::load(&config.join(OPEN_FILES_FILE), PATHS).expect("loads");
        assert!(saved.is_empty(), "a closed file leaves the saved list");
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn the_selection_is_a_translucent_gray_of_the_text_color() {
        for dark in [false, true] {
            let t = theme(dark);
            let fill = selection_fill(&t);
            assert_eq!(fill.a, SELECTION_ALPHA);
            assert_eq!((fill.r, fill.g, fill.b), (t.text.r, t.text.g, t.text.b));
        }
    }

    #[test]
    fn the_panel_is_darker_than_the_window_in_both_appearances() {
        for dark in [false, true] {
            assert_ne!(panel_fill(dark), theme(dark).bg);
            assert_ne!(panel_fill(dark), theme(dark).card);
        }
    }

    /// The primary-modifier shortcut for `c`: Cmd on macOS, Ctrl elsewhere, as Rune takes it.
    pub(super) fn primary(c: char) -> KeyEvent {
        let mods = if cfg!(target_os = "macos") {
            Mods {
                cmd: true,
                logo: true,
                ..Mods::default()
            }
        } else {
            Mods {
                cmd: true,
                ctrl: true,
                ..Mods::default()
            }
        };
        KeyEvent {
            key: Key::Command(c),
            mods,
        }
    }

    /// The rectangle of the text element that shows `content`.
    fn text_rect(rt: &Runtime<State>, content: &str) -> [f32; 4] {
        rt.elements()
            .into_iter()
            .find(|e| e.text.as_deref() == Some(content))
            .unwrap_or_else(|| panic!("no text element shows {content:?}"))
            .rect
    }

    /// The middle of a rectangle `[x, y, w, h]`.
    fn centre(rect: [f32; 4]) -> (f32, f32) {
        (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5)
    }

    /// A primary-button drag from `from` to `to`, with frames in between so the selection starts.
    fn drag(rt: &mut Runtime<State>, from: (f32, f32), to: (f32, f32)) {
        rt.pointer_down(from.0, from.1);
        rt.frame(0.0);
        rt.pointer_move(to.0, to.1);
        rt.frame(0.0);
        rt.pointer_up(to.0, to.1);
        rt.frame(0.0);
    }

    /// A sample with a heading and two paragraphs, which copies as three lines.
    const TWO_PARAGRAPHS: &str = "# Title\n\nFirst paragraph.\n\nSecond paragraph.\n";

    /// A runtime showing `markdown`, with a memory clipboard attached and the entrance settled.
    fn copying_runtime(markdown: &str) -> (Runtime<State>, rune::clipboard::MemoryClipboard) {
        let mut rt = Runtime::new(state_of(markdown), view, (900.0, 700.0), env());
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        settle(&mut rt);
        (rt, board)
    }

    #[test]
    fn ctrl_a_then_ctrl_c_copies_the_whole_document() {
        let (mut rt, board) = copying_runtime(TWO_PARAGRAPHS);
        rt.key(primary('a'));
        rt.frame(0.1);
        rt.key(primary('c'));
        rt.frame(0.2);
        let copied = board.content().expect("ctrl+c copied something");
        assert_eq!(copied.text(), "Title\nFirst paragraph.\nSecond paragraph.");
    }

    #[test]
    fn dragging_across_paragraphs_selects_and_copies_the_text_between() {
        let (mut rt, board) = copying_runtime(TWO_PARAGRAPHS);
        let first = text_rect(&rt, "First paragraph.");
        let second = text_rect(&rt, "Second paragraph.");
        drag(
            &mut rt,
            (first[0] + 1.0, centre(first).1),
            (second[0] + second[2] + 5.0, centre(second).1),
        );
        assert_eq!(
            rt.selected_text().as_deref(),
            Some("First paragraph.\nSecond paragraph.")
        );
        rt.key(primary('c'));
        rt.frame(0.1);
        let copied = board.content().expect("ctrl+c copied the selection");
        assert_eq!(copied.text(), "First paragraph.\nSecond paragraph.");
    }

    #[test]
    fn right_click_offers_copy_and_select_all() {
        let (mut rt, _board) = copying_runtime(TWO_PARAGRAPHS);
        let (x, y) = centre(text_rect(&rt, "Second paragraph."));
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.frame(0.0);
        rt.secondary_up(x, y);
        rt.frame(0.0);
        let menu = rt.popup_menu().expect("right-click opens the menu");
        let ids: Vec<&str> = menu
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                PopupEntry::Item(item) => Some(item.id()),
                _ => None,
            })
            .collect();
        assert!(ids.contains(&"copy"), "menu items: {ids:?}");
        assert!(ids.contains(&SELECT_ALL), "menu items: {ids:?}");
    }

    #[test]
    fn select_all_from_the_menu_selects_the_document() {
        let (mut rt, _board) = copying_runtime(TWO_PARAGRAPHS);
        let (x, y) = centre(text_rect(&rt, "Second paragraph."));
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.frame(0.0);
        rt.secondary_up(x, y);
        rt.frame(0.0);
        rt.resolve_popup(Some(SELECT_ALL))
            .expect("select all is in the menu");
        rt.frame(0.1);
        assert_eq!(
            rt.selected_text().as_deref(),
            Some("Title\nFirst paragraph.\nSecond paragraph.")
        );
    }

    #[test]
    fn copy_from_the_menu_copies_the_selection() {
        let (mut rt, board) = copying_runtime(TWO_PARAGRAPHS);
        rt.key(primary('a'));
        rt.frame(0.1);
        let (x, y) = centre(text_rect(&rt, "Second paragraph."));
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.frame(0.0);
        rt.secondary_up(x, y);
        rt.frame(0.0);
        rt.resolve_popup(Some("copy")).expect("copy is in the menu");
        rt.frame(0.1);
        let copied = board.content().expect("the menu's copy copied something");
        assert_eq!(copied.text(), "Title\nFirst paragraph.\nSecond paragraph.");
    }

    #[test]
    fn table_cells_and_code_blocks_copy_with_the_text() {
        let markdown = "| Name | Value |\n| --- | --- |\n| a | 1 |\n\n```\nfn main() {}\n```\n";
        let (mut rt, board) = copying_runtime(markdown);
        rt.key(primary('a'));
        rt.frame(0.1);
        rt.key(primary('c'));
        rt.frame(0.2);
        let copied = board.content().expect("ctrl+c copied the document");
        assert!(copied.text().contains("Name\tValue"), "{:?}", copied.text());
        assert!(copied.text().contains("a\t1"), "{:?}", copied.text());
        assert!(
            copied.text().contains("fn main() {}"),
            "{:?}",
            copied.text()
        );
    }

    #[test]
    fn a_thumb_has_no_length_without_a_scroll_range() {
        assert_eq!(thumb_geometry(0.0, 0.0, 500.0), (0.0, 0.0));
        assert_eq!(thumb_geometry(0.0, 100.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn the_thumb_is_the_viewport_share_and_follows_the_offset() {
        assert_eq!(thumb_geometry(0.0, 500.0, 500.0), (0.0, 250.0));
        assert_eq!(thumb_geometry(250.0, 500.0, 500.0), (125.0, 250.0));
        assert_eq!(thumb_geometry(500.0, 500.0, 500.0), (250.0, 250.0));
    }

    #[test]
    fn the_thumb_keeps_a_minimum_length_and_stays_in_the_track() {
        let (top, len) = thumb_geometry(1_000_000.0, 1_000_000.0, 100.0);
        assert_eq!(len, SCROLL_THUMB_MIN);
        assert_eq!(top, 100.0 - SCROLL_THUMB_MIN);
    }

    /// A document of `count` paragraphs, long enough to scroll in the test window.
    fn long_document(count: usize) -> String {
        (0..count)
            .map(|i| format!("Paragraph {i} with some words.\n\n"))
            .collect::<Vec<_>>()
            .concat()
    }

    fn thumb_rect(rt: &Runtime<State>) -> [f32; 4] {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("scroll-thumb"))
            .expect("scroll thumb")
            .rect
    }

    #[test]
    fn the_thumb_shows_only_when_the_document_scrolls() {
        let (short, _) = copying_runtime(TWO_PARAGRAPHS);
        assert_eq!(thumb_rect(&short)[3], 0.0);
        let (long, _) = copying_runtime(&long_document(200));
        assert!(thumb_rect(&long)[3] > 0.0);
    }

    #[test]
    fn dragging_the_thumb_scrolls_the_document() {
        let (mut rt, _board) = copying_runtime(&long_document(200));
        let before = rt.state.scroll_y;
        let (x, y) = centre(thumb_rect(&rt));
        drag(&mut rt, (x, y), (x, y + 100.0));
        assert!(
            rt.state.scroll_y > before + 1.0,
            "{before} -> {}",
            rt.state.scroll_y
        );
    }

    #[test]
    fn the_theme_choice_picks_dark_unless_light_or_dark_is_forced() {
        assert!(!is_dark(ThemeMode::Light, true));
        assert!(is_dark(ThemeMode::Dark, false));
        assert!(is_dark(ThemeMode::Auto, true));
        assert!(!is_dark(ThemeMode::Auto, false));
    }

    #[test]
    fn the_system_accent_is_the_system_color_and_named_accents_are_rune_s() {
        let system = rune::Color::srgb(0x12_34_56);
        assert_eq!(accent_color(Accent::System, true, system), system);
        assert_eq!(
            accent_color(Accent::Blue, true, system),
            tok::accent(0, true)
        );
        assert_ne!(
            accent_color(Accent::Blue, true, system),
            accent_color(Accent::Pink, true, system)
        );
        assert_ne!(
            accent_color(Accent::Blue, true, system),
            accent_color(Accent::Blue, false, system)
        );
    }

    #[test]
    fn the_gear_opens_the_settings_dialog_and_its_button_closes_it() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
        rt.frame(0.0);
        assert!(rt.find("settings-dialog").is_none());
        click(&mut rt, "settings-button");
        assert!(rt.find("settings-dialog").is_some(), "the gear opens it");
        click(&mut rt, "settings-close");
        assert!(rt.find("settings-dialog").is_none(), "its button closes it");
    }

    #[test]
    fn a_theme_choice_applies_at_once_and_is_saved() {
        let dir = std::env::temp_dir().join(format!("nagira-ui-settings-{}", std::process::id()));
        let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
        rt.state.config_dir = Some(dir.clone());
        rt.frame(0.0);
        click(&mut rt, "settings-button");
        click(&mut rt, "theme-Dark");
        assert_eq!(rt.state.settings.theme, ThemeMode::Dark);
        assert_eq!(
            settings::load(&dir.join(SETTINGS_FILE))
                .expect("settings load")
                .theme,
            ThemeMode::Dark
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_accent_choice_is_kept_in_the_settings() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
        rt.frame(0.0);
        click(&mut rt, "settings-button");
        click(&mut rt, "accent-Pink");
        assert_eq!(rt.state.settings.accent, Accent::Pink);
        click(&mut rt, "accent-System");
        assert_eq!(rt.state.settings.accent, Accent::System);
    }

    /// Runs frames until Rune's colour crossfade and entrance tracks land.
    pub(super) fn settle(rt: &mut Runtime<State>) {
        rt.frame(1.0 / 120.0);
        let mut frames = 0;
        while frames < 240 && rt.frame(1.0 / 120.0) {
            frames += 1;
        }
    }

    #[test]
    fn the_language_picker_lists_the_system_and_each_shipped_language() {
        let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
        rt.frame(0.0);
        click(&mut rt, "settings-button");
        assert!(rt.find("language-system").is_some());
        for language in nagira_i18n::languages() {
            let key = format!("language-{}", language.tag);
            assert!(rt.find(&key).is_some(), "{key} is in the picker");
            assert!(has_text(&rt, language.name), "{} is named", language.name);
        }
    }

    #[test]
    fn picking_a_language_changes_the_text_and_is_saved() {
        let dir = config_folder("picked-language");
        let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
        rt.state.config_dir = Some(dir.clone());
        rt.frame(0.0);
        click(&mut rt, "settings-button");
        click(&mut rt, "language-fr-FR");
        assert_eq!(rt.state.localizer.tag(), "fr-FR");
        assert!(has_text(&rt, "Paramètres"), "the dialog is in French");
        assert_eq!(
            settings::load(&dir.join(SETTINGS_FILE))
                .expect("settings load")
                .language
                .as_deref(),
            Some("fr-FR")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_default_follows_the_system_again() {
        let dir = config_folder("system-language");
        let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
        rt.state.config_dir = Some(dir.clone());
        rt.state.system_tag = Some("fr-CA".to_owned());
        rt.frame(0.0);
        click(&mut rt, "settings-button");
        click(&mut rt, "language-es-ES");
        assert_eq!(rt.state.localizer.tag(), "es-ES");
        click(&mut rt, "language-system");
        assert_eq!(rt.state.localizer.tag(), "fr-FR");
        assert_eq!(rt.state.settings.language, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_saved_language_wins_over_the_system_language_at_start() {
        let config = config_folder("saved-language");
        let saved = Settings {
            language: Some("es-ES".to_owned()),
            ..Settings::default()
        };
        settings::save(&config.join(SETTINGS_FILE), &saved).expect("saves");
        let s = startup(None, Some(&config), Some("fr-FR"));
        assert_eq!(s.localizer.tag(), "es-ES");
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn the_system_language_is_used_when_none_is_saved() {
        let s = startup(None, None, Some("fr-CA"));
        assert_eq!(s.localizer.tag(), "fr-FR");
        let s = startup(None, None, None);
        assert_eq!(s.localizer.tag(), "en-US");
    }
}

#[cfg(test)]
mod edit_tests;
