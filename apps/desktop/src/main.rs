//! Nagira desktop: opens a Markdown file and renders it.
//!
//! `cargo run -p nagira-desktop -- <file.md>` opens the file; add `--snap out.png`
//! after it to render one frame headless (no window), which is what CI can check. Release
//! builds read `--snap` only with `--features tooling`. A
//! file dropped onto the window opens it, replacing the current document. The shown
//! file reloads when it changes on disk. The file is only ever read: the viewer never
//! writes to it.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use nagira_core::CoreError;
use nagira_ui::State;
use rune::{App, AppSpec};

/// The state `main` loads before `rune::run`; `init` hands it to the first frame.
static STATE: OnceLock<State> = OnceLock::new();

/// The app's state factory: reads what `main` loaded, or an empty document.
fn init() -> State {
    STATE.get().cloned().unwrap_or_default()
}

fn main() {
    let path = file_arg();
    let state = match path.as_deref() {
        Some(path) => match open(path) {
            Ok(state) => state,
            Err(err) => {
                eprintln!("nagira: {err}");
                std::process::exit(1);
            }
        },
        None => State::default(),
    };
    let _ = STATE.set(state);
    App::new(AppSpec {
        setup: Some(nagira_ui::setup),
        poll: Some(nagira_ui::poll),
        ..AppSpec::new(
            title(path.as_deref()),
            (900.0, 700.0),
            init,
            nagira_ui::view,
        )
    })
    .run();
}

/// The file to open: the first command-line argument that is not a flag.
fn file_arg() -> Option<PathBuf> {
    rune::extra_args()
        .iter()
        .find(|arg| !arg.starts_with('-'))
        .map(PathBuf::from)
}

/// Opens `path` as the only file in the list. Reading only: the file on disk is never touched.
fn open(path: &Path) -> Result<State, CoreError> {
    State::open_file(path)
}

/// The window title: the app name, plus the open file's name when there is one.
fn title(path: Option<&Path>) -> String {
    nagira_ui::window_title(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_render::{Item, Role};

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md")
    }

    fn has_row(state: &State, pred: impl Fn(Role) -> bool) -> bool {
        state
            .items
            .iter()
            .any(|item| matches!(item, Item::Row(row) if pred(row.role)))
    }

    #[test]
    fn opening_the_fixture_renders_its_elements() {
        let state = open(&fixture()).expect("fixture loads");
        assert!(!state.items.is_empty());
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
        assert_eq!(title(Some(Path::new("notes.md"))), "Nagira — notes.md");
        assert_eq!(title(None), "Nagira");
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_panic() {
        let err = open(Path::new("does/not/exist.md")).unwrap_err();
        assert!(matches!(err, CoreError::Read { .. }), "{err}");
    }
}
