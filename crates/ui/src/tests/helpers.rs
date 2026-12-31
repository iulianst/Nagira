//! What the view's tests share.

use super::folder::test_folder;
use crate::dialog::{Next, Prompt};
use crate::view::panel::*;
use crate::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime, Waker};
use std::fs;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// What waits for the answer to the question about a change of the file. An error is what is up in its place.
pub(crate) fn asked_change(s: &State) -> Result<Option<Next>, Option<Dialog>> {
    match &s.dialog {
        Some(Dialog::Prompt(Prompt::Changed(asked))) => Ok(asked.next.clone()),
        other => Err(other.clone()),
    }
}

pub(crate) fn state_of(markdown: &str) -> State {
    State::new(reading_items(markdown))
}

pub(crate) fn env() -> Env {
    Env {
        system_dark: false,
        scale: 2.0,
    }
}

pub(crate) const ZOOM_MARKDOWN: &str =
    "# Heading\n\nbody\n\n```\ncode\n```\n\n| Header | Value |\n| --- | --- |\n| cell | 42 |\n";

pub(crate) fn zoom_runtime() -> Runtime<State> {
    let mut rt = Runtime::new(state_of(ZOOM_MARKDOWN), view, (600.0, 600.0), env());
    rt.frame(0.0);
    rt.pointer_move(200.0, 100.0);
    rt
}

pub(crate) fn sizes(rt: &Runtime<State>) -> Vec<(f32, f32)> {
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

pub(crate) fn assert_scaled(actual: &[(f32, f32)], base: &[(f32, f32)], scale: f32) {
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

pub(crate) fn fixture() -> PathBuf {
    open_files::resolve(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md"),
    )
}

pub(crate) fn has_text(rt: &Runtime<State>, text: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(text))
}

pub(crate) fn built_paragraphs(rt: &Runtime<State>) -> Vec<String> {
    rt.elements()
        .iter()
        .filter_map(|e| e.text.clone())
        .filter(|t| t.starts_with("Paragraph "))
        .collect()
}

pub(crate) fn second() -> PathBuf {
    open_files::resolve(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/notes.md"),
    )
}

pub(crate) fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Closes a listed file through its item menu: a right press on its row, then Close.
pub(crate) fn close_from_menu(rt: &mut Runtime<State>, row: &str) {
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

pub(crate) fn panel_files(rt: &Runtime<State>) -> Vec<String> {
    rt.elements()
        .iter()
        .filter_map(|e| e.text.clone())
        .filter(|t| Path::new(t).extension().is_some_and(|ext| ext == "md"))
        .collect()
}

/// A copy of the sample document in a folder of its own, so a test can change it.
pub(crate) fn scratch_copy(name: &str) -> PathBuf {
    let file = test_folder(name).join("sample.md");
    fs::copy(fixture(), &file).expect("copy the sample");
    open_files::resolve(&file)
}

/// Saves `file` with new content until the watcher's reload of it is shown. The watch starts
/// asynchronously, so each save is repeated a second later in case it landed before the watch.
pub(crate) fn save_until_shown(rt: &mut Runtime<State>, file: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut next_save = Instant::now();
    let mut n = 0;
    let has_come = |rt: &mut Runtime<State>| {
        let before = rt.state.items_revision;
        rt.update(|s, tx| {
            io::apply_arrived(s, tx);
        });
        rt.state.items_revision != before
    };
    while !has_come(rt) {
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
pub(crate) fn opened(path: &Path) -> State {
    startup(Some(path), None, None)
}

/// Where a config folder can be. It is not there yet, since the app makes it.
pub(crate) fn config_folder(name: &str) -> PathBuf {
    test_folder(name).join("config")
}

/// The primary-modifier shortcut for `c`: Cmd on macOS, Ctrl elsewhere, as Rune takes it.
pub(crate) fn primary(c: char) -> KeyEvent {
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
pub(crate) fn text_rect(rt: &Runtime<State>, content: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some(content))
        .unwrap_or_else(|| panic!("no text element shows {content:?}"))
        .rect
}

/// The middle of a rectangle `[x, y, w, h]`.
pub(crate) fn centre(rect: [f32; 4]) -> (f32, f32) {
    (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5)
}

/// A primary-button drag from `from` to `to`, with frames in between so the selection starts.
pub(crate) fn drag(rt: &mut Runtime<State>, from: (f32, f32), to: (f32, f32)) {
    rt.pointer_down(from.0, from.1);
    rt.frame(0.0);
    rt.pointer_move(to.0, to.1);
    rt.frame(0.0);
    rt.pointer_up(to.0, to.1);
    rt.frame(0.0);
}

/// A sample with a heading and two paragraphs, which copies as three lines.
pub(crate) const TWO_PARAGRAPHS: &str = "# Title\n\nFirst paragraph.\n\nSecond paragraph.\n";

/// A runtime showing `markdown`, with a memory clipboard attached and the entrance settled.
pub(crate) fn copying_runtime(
    markdown: &str,
) -> (Runtime<State>, rune::clipboard::MemoryClipboard) {
    let mut rt = Runtime::new(state_of(markdown), view, (900.0, 700.0), env());
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    settle(&mut rt);
    (rt, board)
}

/// A document of `count` paragraphs, long enough to scroll in the test window.
pub(crate) fn long_document(count: usize) -> String {
    (0..count)
        .map(|i| format!("Paragraph {i} with some words.\n\n"))
        .collect::<Vec<_>>()
        .concat()
}

pub(crate) fn thumb_rect(rt: &Runtime<State>) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("scroll-thumb"))
        .expect("scroll thumb")
        .rect
}

/// Runs frames until Rune's colour crossfade and entrance tracks land.
pub(crate) fn settle(rt: &mut Runtime<State>) {
    rt.frame(1.0 / 120.0);
    let mut frames = 0;
    while frames < 240 && rt.frame(1.0 / 120.0) {
        frames += 1;
    }
}

/// The window of `state`, whose page has one diagram or formula, once it is known what comes of it.
pub(crate) fn answered(mut state: State, height: f32) -> Runtime<State> {
    let (woken, wakes) = mpsc::channel();
    let wake: Waker = Arc::new(move || {
        // The test waits for the first only.
        let _ = woken.send(());
    });
    state.diagrams.start(wake.clone());
    state.formulas.start(wake);
    let mut rt = Runtime::new(state, view, (900.0, height), env());
    rt.poll = Some(poll);
    settle(&mut rt);
    let answer = wakes.recv_timeout(Duration::from_secs(20));
    answer.expect("the work ends");
    settle(&mut rt);
    rt
}
