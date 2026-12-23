//! `cargo run -p edit-trial-spike --release -- --measure <file.md>` times the page, headless.
//! `cargo run -p edit-trial-spike -- <file.md>` opens a window for the checks by hand with an input
//! method. A key starts a check, which runs a few seconds later, so a composition can be opened in
//! between. The terminal shows the document's text after each check and each second it changes.

#![forbid(unsafe_code)]

mod measure;

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use edit_trial_spike::layer;
use edit_trial_spike::page::{Others, PAGE_KEY, Page};
use rune::{App, AppSpec, Cx, El, Key, KeyEvent, TextStyle, Tx, Waker, col, el, text};

const DELAY: Duration = Duration::from_secs(5);
/// How much of the document the terminal shows, in characters.
const SHOWN: usize = 200;
const HELP: &str = "Click in a block, press a key below, then start composing. The check runs 5 seconds later.\n\
    Ctrl+1 change the blocks around   Ctrl+2 scroll away   Ctrl+3 commit on the model only\n\
    Ctrl+4 commit by leaving the field and coming back   Ctrl+5 now: select from the first block to the caret\n\
    Dragging with the mouse selects too.";

#[derive(Clone, Copy, Debug)]
enum Check {
    ChangeAround,
    ScrollAway,
    CommitModel,
    CommitByBlur,
}

static PAGE: OnceLock<Page> = OnceLock::new();
static WAKER: OnceLock<Waker> = OnceLock::new();
static DUE: Mutex<Option<(Instant, Check)>> = Mutex::new(None);
static PRINTED: Mutex<String> = Mutex::new(String::new());

fn main() {
    let args = rune::extra_args();
    let path = args
        .iter()
        .find(|arg| !arg.starts_with('-'))
        .map_or_else(default_fixture, PathBuf::from);
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("edit-trial: {}: {err}", path.display());
            std::process::exit(1);
        }
    };
    if args.iter().any(|arg| arg == "--measure") {
        measure::run(&source);
        return;
    }
    let _ = PAGE.set(Page::new(&source, Others::ReadOnly));
    App::new(AppSpec {
        setup: Some(|_: &mut Page, wake: Waker| {
            let _ = WAKER.set(wake);
        }),
        poll: Some(poll),
        ..AppSpec::new("Nagira edit trial", (900.0, 700.0), init, view)
    })
    .on_key_capture(key)
    .run();
}

fn default_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md")
}

fn init() -> Page {
    PAGE.get()
        .cloned()
        .unwrap_or_else(|| Page::new("", Others::ReadOnly))
}

fn view(page: &Page, cx: &mut Cx<Page>) -> El {
    col()
        .w_full()
        .h_full()
        .child(
            col()
                .w_full()
                .padding(8.0)
                .child(text(HELP).font(TextStyle::new(13.0, 400.0))),
        )
        .child(col().w_full().padding(8.0).child(
            text(format!("Text now: {:?}", page.source())).font(TextStyle::new(13.0, 700.0)),
        ))
        .child(el().w_full().grow(1.0).child(layer::view(page, cx)))
}

fn key(page: &mut Page, ev: &KeyEvent, _: &mut Tx) -> bool {
    let Key::Command(digit) = ev.key else {
        return false;
    };
    let check = match digit {
        '1' => Check::ChangeAround,
        '2' => Check::ScrollAway,
        '3' => Check::CommitModel,
        '4' => Check::CommitByBlur,
        '5' => {
            hold(page);
            return true;
        }
        _ => return false,
    };
    println!("{check:?} in {} seconds", DELAY.as_secs());
    if let Ok(mut due) = DUE.lock() {
        *due = Some((Instant::now() + DELAY, check));
    }
    std::thread::spawn(|| {
        // The second wake shows what the input method did after the check.
        for wait in [DELAY + Duration::from_millis(50), Duration::from_secs(1)] {
            std::thread::sleep(wait);
            if let Some(wake) = WAKER.get() {
                wake();
            }
        }
    });
    true
}

/// Selects from the second character of the first block to the caret.
fn hold(page: &mut Page) {
    let Some(id) = page.active else { return };
    let first = page.blocks[0].id;
    if let Some(block) = page.block_mut(id).filter(|_| id != first) {
        let end = block.text.edit.range().1;
        page.held = Some(((first, 1), (id, end)));
        log("selected from the first block to the caret");
        println!("selected from the first block to the caret; the next composition replaces it");
    }
}

fn poll(page: &mut Page, _: f64, tx: &mut Tx) -> bool {
    let check = DUE.lock().ok().and_then(|mut due| {
        let ready = due.is_some_and(|(at, _)| Instant::now() >= at);
        if ready { due.take() } else { None }
    });
    if let Some((_, check)) = check {
        println!("{check:?}");
        log(&format!("{check:?} composing: {}", is_composing(page)));
        run(page, check, tx);
    }
    print(page);
    check.is_some()
}

fn run(page: &mut Page, check: Check, tx: &mut Tx) {
    match check {
        Check::ChangeAround => {
            let active = page.active.and_then(|id| page.index_of(id)).unwrap_or(0);
            page.insert(active, "A block added above.\n\n");
            if let Some(next) = page.blocks.get_mut(active + 2) {
                next.text.replace(0..0, "Changed: ");
            }
        }
        Check::ScrollAway => tx.scroll_to_y(PAGE_KEY, 1.0e6),
        Check::CommitModel => {
            println!("  committed: {}", page.commit());
        }
        Check::CommitByBlur => page.commit_by_blur(tx),
    }
}

/// Prints the start of the document when it changed.
fn print(page: &Page) {
    let now: String = page.source().chars().take(SHOWN).collect();
    if let Ok(mut printed) = PRINTED.lock()
        && *printed != now
    {
        println!("  text: {now:?}");
        log(&format!("text: {now:?} composing: {}", is_composing(page)));
        *printed = now;
    }
}

fn is_composing(page: &Page) -> bool {
    let index = page.active.and_then(|id| page.index_of(id));
    index.is_some_and(|index| page.blocks[index].text.edit.is_composing())
}

/// Adds a line to `edit-trial.log`, beside the program, for reading after a check by hand.
fn log(line: &str) {
    let Ok(path) = std::env::current_exe().map(|exe| exe.with_file_name("edit-trial.log")) else {
        return;
    };
    let file = OpenOptions::new().create(true).append(true).open(path);
    if let Err(err) = file.and_then(|mut file| writeln!(file, "{line}")) {
        eprintln!("edit-trial: the log: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn the_page_scrolls_in_the_window() {
        let page = Page::new(&"more\n\n".repeat(200), Others::ReadOnly);
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(page, view, (900.0, 700.0), env);
        rt.frame(0.0);
        let elements = rt.elements();
        let shown = elements
            .iter()
            .find(|e| e.key.as_deref() == Some(PAGE_KEY))
            .expect("the page");
        assert!(shown.rect[1] + shown.rect[3] <= 700.0, "{:?}", shown.rect);
        let (x, y) = (400.0, 400.0);
        rt.pointer_move(x, y);
        for _ in 0..20 {
            rt.wheel(x, y, -200.0);
            rt.frame(0.1);
        }
        rt.settle_all();
        rt.frame(0.1);
        let top = rt.find("block-0").map(|(_, y)| y);
        assert!(top.is_none_or(|y| y < 0.0), "scrolled: {top:?}");
    }
}
