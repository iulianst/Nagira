//! Nagira desktop: opens a Markdown file and renders it.
//!
//! `cargo run -p nagira-desktop -- <file.md>` opens the file; add `--snap out.png`
//! after it to render one frame headless (no window), which is what CI can check. Release
//! builds read `--snap` only with `--features tooling`. A
//! file dropped onto the window opens it, replacing the current document. The shown
//! file reloads when it changes on disk. The files open last time reopen at start, and a file that
//! is gone stays in the list, struck through. The file is written only when an edit is saved.
// A release build on Windows opens its window alone, without a console beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use nagira_ui::State;
use rune::{App, AppSpec};

/// How long the log can be when the app starts.
const LOG_BYTES: u64 = 256 * 1024;

/// The state `main` loads before `rune::run`; `init` hands it to the first frame.
static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The app's state factory: takes what `main` loaded, so the document is held once. An empty state
/// when there is nothing to take.
fn init() -> State {
    STATE
        .lock()
        .ok()
        .and_then(|mut state| state.take())
        .unwrap_or_default()
}

fn main() {
    let path = file_arg();
    let config = nagira_platform::config_dir();
    start_log(config.as_deref());
    let state = nagira_ui::startup(
        path.as_deref(),
        config.as_deref(),
        nagira_i18n::system_locale().as_deref(),
    );
    let title = nagira_ui::window_title(&state);
    if let Ok(mut slot) = STATE.lock() {
        *slot = Some(state);
    }
    App::new(AppSpec {
        setup: Some(nagira_ui::setup),
        poll: Some(nagira_ui::poll),
        ..AppSpec::new(title, (900.0, 700.0), init, nagira_ui::view)
    })
    .on_key_capture(nagira_ui::key)
    .on_quit_request(nagira_ui::quit_request)
    .run();
}

/// Logs warnings and errors to the console in a debug build. A release build has none on Windows, so it
/// logs to `nagira.log` in the app's folder.
fn start_log(folder: Option<&Path>) {
    let log =
        tracing_subscriber::fmt().with_max_level(tracing_subscriber::filter::LevelFilter::WARN);
    let file = folder.filter(|_| !cfg!(debug_assertions));
    match file.and_then(|folder| open_log(&folder.join("nagira.log")).ok()) {
        Some(file) => log.with_writer(Mutex::new(file)).init(),
        None => log.with_writer(io::stderr).init(),
    }
}

/// Opens the log to add to it. One that has grown long starts again.
fn open_log(path: &Path) -> io::Result<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(path).is_ok_and(|meta| meta.len() > LOG_BYTES) {
        fs::remove_file(path)?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// The file to open: the first command-line argument that is not a flag.
fn file_arg() -> Option<PathBuf> {
    rune::extra_args()
        .iter()
        .find(|arg| !arg.starts_with('-'))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_render::{Item, Role};
    use std::io::Write;

    fn fixture() -> PathBuf {
        nagira_core::open_files::resolve(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md"),
        )
    }

    fn has_row(state: &State, pred: impl Fn(Role) -> bool) -> bool {
        state
            .items
            .iter()
            .any(|item| matches!(item, Item::Row(row) if pred(row.role)))
    }

    #[test]
    fn opening_the_fixture_renders_its_elements() {
        let state = nagira_ui::startup(Some(&fixture()), None, None);
        assert_ne!(state.items.len(), 0);
        assert!(has_row(&state, |role| role == Role::Heading(1)));
        assert!(has_row(&state, |role| role == Role::Heading(6)));
        assert!(has_row(&state, |role| role == Role::CodeBlock));
        assert!(has_row(&state, |role| role == Role::ThematicBreak));
        assert!(has_row(&state, |role| role == Role::Paragraph));
        assert!(
            state
                .items
                .iter()
                .any(|item| matches!(item, Item::Table(_)))
        );
    }

    #[test]
    fn the_title_names_the_open_file() {
        let state = nagira_ui::startup(Some(&fixture()), None, None);
        assert_eq!(
            nagira_ui::window_title(&state),
            format!("Nagira — {}", fixture().display())
        );
        assert_eq!(nagira_ui::window_title(&State::default()), "Nagira");
    }

    #[test]
    fn the_log_goes_on_until_it_is_long() {
        let folder = std::env::temp_dir().join(format!("nagira-log-{}", std::process::id()));
        let path = folder.join("nagira.log");
        let length = || fs::metadata(&path).expect("the log").len();
        for _ in 0..2 {
            let mut log = open_log(&path).expect("the log opens");
            log.write_all(b"a line\n").expect("it is written");
        }
        assert_eq!(length(), 14);
        fs::write(&path, vec![b'a'; LOG_BYTES as usize + 1]).expect("a long log");
        open_log(&path).expect("the log opens");
        assert_eq!(length(), 0);
        fs::remove_dir_all(&folder).expect("the folder goes");
    }

    #[test]
    fn a_file_that_cannot_be_opened_leaves_an_empty_window() {
        let state = nagira_ui::startup(Some(Path::new("does/not/exist.md")), None, None);
        assert_eq!(state.items, []);
        assert_eq!(state.shown_path(), None);
    }
}
