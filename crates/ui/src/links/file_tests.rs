//! Links to files, with real files in a folder of their own.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nagira_core::open_files::resolve;
use nagira_i18n::Message;
use rune::Runtime;

mod clicks;
mod leaving;
mod question;

use super::open::Followed;
use super::tests::{below_the_top, click, failure, links_of, long, place_of, press_enter, window};
use crate::dialog::{Answer, Dialog, Next, Prompt};
use crate::io::{self, Io, Job};
use crate::mode::Mode;
use crate::tests::helpers::{centre, opened, settle};
use crate::{State, edits, set_mode, window_title};

/// A new folder with the folder `docs`, which has these files.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nagira-links-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let docs = dir.join("docs");
    fs::create_dir_all(&docs).expect("a folder");
    for (file, text) in files {
        fs::write(docs.join(file), text).expect("it writes");
    }
    resolve(&docs)
}

fn showing(file: &Path) -> Runtime<State> {
    window(opened(file))
}

/// Shows `file`, with file work that waits.
fn held(file: &Path) -> Runtime<State> {
    let mut rt = showing(file);
    io::hold(&mut rt.state);
    rt
}

/// Does the file work that waits, and what comes of it.
fn run_jobs(rt: &mut Runtime<State>) {
    for _ in 0..4 {
        rt.update(io::run_held);
        settle(rt);
    }
}

fn type_at_the_end(rt: &mut Runtime<State>) {
    rt.update(|s, _| {
        let doc = s.doc.as_mut().expect("a document");
        doc.set_caret(doc.text().len());
        doc.paste("!");
    });
    settle(rt);
}

fn text_of(rt: &Runtime<State>) -> &str {
    rt.state.doc.as_ref().expect("a document").text()
}

fn is_dirty(rt: &Runtime<State>) -> bool {
    rt.state.doc.as_ref().expect("a document").is_dirty()
}

fn answer(rt: &mut Runtime<State>, answer: Answer) {
    rt.update(move |s, tx| edits::answer(s, tx, answer));
    settle(rt);
}

fn is_asked(rt: &Runtime<State>) -> bool {
    matches!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Unsaved(Next::Follow(..))))
    )
}

/// The byte of the caret in the shown document.
fn caret(rt: &Runtime<State>) -> usize {
    match &rt.state.page {
        Some(page) => page.caret() as usize,
        None => rt.state.doc.as_ref().expect("a document").edit.focus,
    }
}

fn rect_of(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no {key}")).rect
}

/// Whether the line of the caret is on the screen. No line of Source Edit is wrapped here.
fn is_caret_in_view(rt: &Runtime<State>, heading: &str) -> bool {
    let view = rect_of(rt, "doc");
    let y = if rt.state.mode == Mode::Source {
        let [_, top, _, height] = rect_of(rt, "source");
        let text = text_of(rt);
        let line = text[..caret(rt)].matches('\n').count();
        top + height * line as f32 / (text.matches('\n').count() + 1) as f32
    } else {
        let elements = rt.elements();
        let found = elements.iter().find(|e| {
            e.text
                .as_deref()
                .is_some_and(|text| text.ends_with(heading))
        });
        let Some(found) = found else {
            return false;
        };
        found.rect[1]
    };
    view[1] <= y && y < view[1] + view[3]
}

/// A second click right after the first, held for so many seconds and pulled down so far.
fn click_again(rt: &mut Runtime<State>, (x, y): (f32, f32), held: f64, pulled: f32) {
    rt.pointer_down(x, y);
    rt.frame(0.01);
    rt.frame(held);
    if pulled > 0.0 {
        rt.pointer_move(x, y + pulled);
        rt.frame(0.01);
    }
    rt.pointer_up(x, y + pulled);
    rt.frame(0.01);
    rt.frame(0.01);
}

/// A first click, whose result is on the screen after a short time.
fn click_once(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..5 {
        rt.frame(0.01);
    }
}

/// Lines that are links to `dest` all over the page.
fn link_lines(dest: &str) -> String {
    format!("[{}]({dest})\n", "w".repeat(90)).repeat(40)
}

#[test]
fn a_link_opens_a_file_at_its_heading() {
    let far = format!(
        "{}# Far\n\n{}",
        "text\n\n".repeat(7_500),
        "text\n\n".repeat(100)
    );
    let b = long("start", "# X");
    let docs = folder(
        "opens",
        &[("a.md", ""), ("b.md", &b), ("b c.md", &b), ("far.md", &far)],
    );
    let address = docs.to_string_lossy().replace('\\', "/");
    let slash = if cfg!(windows) { "/" } else { "" };
    for (dest, file, heading) in [
        ("b.md#x", "b.md", "X"),
        ("../docs/b.md#x", "b.md", "X"),
        ("b%20c.md#x", "b c.md", "X"),
        ("b%20c.md?q#X", "b c.md", "X"),
        (&format!("file://{slash}{address}/b.md#x"), "b.md", "X"),
        (&format!("{address}/b.md#x"), "b.md", "X"),
        ("far.md#far", "far.md", "Far"),
        ("b.md", "b.md", ""),
        ("b.md#", "b.md", ""),
        ("b.md#top", "b.md", ""),
    ] {
        fs::write(docs.join("a.md"), long("start", &format!("[a](<{dest}>)"))).expect("it writes");
        let mut rt = showing(&docs.join("a.md"));
        rt.update(|s, tx| tx.scroll_key_to(crate::view::item_key(s, 201), 0.0));
        settle(&mut rt);
        press_enter_or_click(&mut rt, dest.len() % 2 == 0);
        let path = docs.join(file);
        assert_eq!(rt.state.shown_path(), Some(path.as_path()), "{dest}");
        assert_eq!(rt.state.files.len(), 2, "{dest}");
        assert!(window_title(&rt.state).contains(file), "{dest}");
        assert_eq!(failure(&rt), None, "{dest}");
        if heading.is_empty() {
            assert!(rt.state.scroll_y.abs() < 0.5, "{dest}");
        } else {
            let below = below_the_top(&rt, heading);
            assert!(below.abs() < 1.0, "{dest}: {below}");
            assert!(rt.state.scroll_y > 1_000.0, "{dest}");
        }
    }
}

fn press_enter_or_click(rt: &mut Runtime<State>, is_key: bool) {
    if is_key {
        press_enter(rt, "a");
    } else {
        click(rt, "a");
    }
}

#[test]
fn a_file_opens_in_the_mode_it_was_last_used_in() {
    let docs = folder(
        "modes",
        &[("a.md", "[a](b.md#x) [b](b.md#top) [c](b.md#no)")],
    );
    let b = docs.join("b.md");
    let open = |link: &str, mode: Mode| {
        let mut rt = showing(&docs.join("a.md"));
        rt.state.file_modes.set(&b, mode);
        click(&mut rt, link);
        assert_eq!(rt.state.mode, mode);
        assert!(!is_dirty(&rt));
        rt
    };
    for (middle, line_break, bom) in [
        ("# *X*", "\n", ""),
        ("> - # X", "\r\n", "\u{feff}"),
        ("X\n===", "\r\n", ""),
        ("- [ ] a\n\n  ## X", "\n", "\u{feff}"),
    ] {
        let [start, middle] =
            [long("start", middle).as_str(), middle].map(|text| text.replace('\n', line_break));
        fs::write(&b, format!("{bom}{start}")).expect("it writes");
        let heading = start.find(&middle).expect("the heading");
        for mode in [Mode::Edit, Mode::Source] {
            let rt = open("a", mode);
            let first = match mode {
                // The `*` is hidden.
                Mode::Edit => middle.find(['*', 'X']),
                _ => middle.find(['#', 'X']),
            };
            let expected = heading + first.expect("it is there");
            assert_eq!(caret(&rt), expected, "{middle:?}, {mode:?}");
            assert!(is_caret_in_view(&rt, "X"), "{middle:?}, {mode:?}");
            assert_eq!(failure(&rt), None);
        }
    }
    for mode in [Mode::Edit, Mode::Source] {
        for (link, message) in [
            ("b", None),
            ("c", Some((Message::HeadingNotFound, "b.md#no"))),
        ] {
            let rt = open(link, mode);
            assert_eq!(failure(&rt), message, "{mode:?}");
            assert!(rt.state.scroll_y.abs() < 0.5, "{link}, {mode:?}");
        }
    }
}

#[test]
fn a_mode_chosen_while_the_file_loads_is_no_obstacle() {
    let b = long("start", "# X");
    let docs = folder("while", &[("a.md", "[a](b.md#x)"), ("b.md", &b)]);
    let mut rt = held(&docs.join("a.md"));
    rt.state.file_modes.set(&docs.join("b.md"), Mode::Source);
    click(&mut rt, "a");
    rt.update(|s, tx| set_mode(s, tx, Mode::Source));
    settle(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(caret(&rt), b.find('#').expect("the heading"));
    assert!(is_caret_in_view(&rt, "X"));
}

#[test]
fn the_shown_file_is_not_read_again() {
    let text = long("[a](a.md#x) [b](a.md#no) [c](a.md) [d](d.md#x)", "# X");
    let docs = folder("shown", &[("a.md", &text)]);
    let a = docs.join("a.md");
    let is_linked = symlink(&a, &docs.join("d.md"));
    for is_gone in [false, true] {
        for link in ["a", "b", "c", "d"] {
            if link == "d" && (is_gone || !is_linked) {
                continue;
            }
            fs::write(&a, &text).expect("it writes");
            let mut rt = held(&a);
            type_at_the_end(&mut rt);
            let edited = text_of(&rt).to_owned();
            if is_gone {
                fs::remove_file(&a).expect("it goes");
            }
            click(&mut rt, link);
            rt.update(io::run_held);
            settle(&mut rt);
            assert_no_jobs(&rt);
            assert_eq!(text_of(&rt), edited, "{link}");
            assert!(is_dirty(&rt));
            assert_eq!(rt.state.shown_path(), Some(a.as_path()));
            assert_eq!(rt.state.files.len(), 1);
            match link {
                "b" => {
                    let shown = Some((Message::HeadingNotFound, "a.md#no"));
                    assert_eq!(failure(&rt), shown);
                    assert!(rt.state.scroll_y.abs() < 0.5);
                }
                "c" => assert_eq!(rt.state.dialog, None),
                _ => {
                    assert_eq!(rt.state.dialog, None, "{link}, {is_gone}");
                    assert!(below_the_top(&rt, "X").abs() < 1.0, "{link}");
                }
            }
        }
    }
    // In another mode, chosen meanwhile, nothing moves.
    fs::write(&a, &text).expect("it writes");
    let mut rt = held(&a);
    click(&mut rt, "a");
    rt.update(|s, tx| set_mode(s, tx, Mode::Source));
    settle(&mut rt);
    let before = (caret(&rt), rt.state.scroll_y);
    run_jobs(&mut rt);
    assert_eq!((caret(&rt), rt.state.scroll_y), before);
}

fn assert_no_jobs(rt: &Runtime<State>) {
    let Io::Held(jobs) = &rt.state.io else {
        panic!("the jobs wait");
    };
    let jobs = jobs.lock().expect("the jobs");
    assert!(!jobs.jobs().any(|job| matches!(job, Job::Load(_))));
}

#[cfg(unix)]
fn symlink(from: &Path, to: &Path) -> bool {
    std::os::unix::fs::symlink(from, to).is_ok()
}

/// Windows allows it only to some users.
#[cfg(windows)]
fn symlink(from: &Path, to: &Path) -> bool {
    std::os::windows::fs::symlink_file(from, to).is_ok()
}

#[test]
fn a_missing_file_has_a_message() {
    let docs = folder(
        "missing",
        &[("a.md", &long("start", "[a](../docs/b.md#x)"))],
    );
    let b = docs.join("b.md");
    for is_listed in [false, true] {
        let mut rt = showing(&docs.join("a.md"));
        if is_listed {
            rt.state.join(b.clone());
        }
        rt.update(|s, tx| tx.scroll_key_to(crate::view::item_key(s, 201), 0.0));
        settle(&mut rt);
        let before = below_the_top(&rt, "a");
        click(&mut rt, "a");
        let shown = Some((Message::FileNotFound, "../docs/b.md#x"));
        assert_eq!(failure(&rt), shown, "{is_listed}");
        assert_eq!(rt.state.files.len(), 1 + usize::from(is_listed));
        assert_eq!(rt.state.files.last().expect("a file").missing, is_listed);
        assert!((below_the_top(&rt, "a") - before).abs() < 0.5);
    }
    // It goes while it is read.
    for is_listed in [false, true] {
        fs::write(&b, "# X").expect("it writes");
        let mut rt = held(&docs.join("a.md"));
        if is_listed {
            rt.state.join(b.clone());
        }
        rt.update(|s, tx| tx.scroll_key_to(crate::view::item_key(s, 201), 0.0));
        settle(&mut rt);
        click(&mut rt, "a");
        rt.update(io::run_held);
        fs::remove_file(&b).expect("it goes");
        run_jobs(&mut rt);
        assert_eq!(
            failure(&rt).map(|(what, _)| what),
            Some(Message::FileNotFound)
        );
        assert_eq!(rt.state.files.last().expect("a file").missing, is_listed);
    }
}

#[test]
fn a_file_that_cannot_be_looked_at_is_not_called_missing() {
    let docs = folder("unseen", &[("a.md", "a")]);
    // No system looks at such a path. It stands for one in a folder that may not be read.
    let unseen = docs.join("b\0.md");
    let mut rt = showing(&docs.join("a.md"));
    rt.state.join(unseen.clone());
    let followed = Followed {
        heading: None,
        shown: "b.md".to_owned(),
    };
    rt.update(move |s, tx| edits::leave_or_run(s, tx, Next::Follow(unseen, followed)));
    settle(&mut rt);
    let what = failure(&rt).map(|(what, _)| what);
    assert_eq!(what, Some(Message::OpenFailed));
    assert!(!rt.state.files[1].missing);
}

#[test]
fn a_missing_heading_opens_the_file_at_its_start() {
    let docs = folder(
        "no-heading",
        &[
            ("a.md", "[a](b.md#no%20x)"),
            ("b.md", &long("start", "# X")),
        ],
    );
    let mut rt = showing(&docs.join("a.md"));
    click(&mut rt, "a");
    assert_eq!(
        failure(&rt),
        Some((Message::HeadingNotFound, "b.md#no%20x"))
    );
    assert_eq!(rt.state.shown_path(), Some(docs.join("b.md").as_path()));
    assert!(rt.state.scroll_y.abs() < 0.5);
}

#[test]
fn a_folder_is_no_markdown_file() {
    let docs = folder("folder", &[("a.md", "[a](x.md) [b](p.md)")]);
    fs::create_dir(docs.join("x.md")).expect("a folder");
    let mut links = vec!["a"];
    if cfg!(unix) {
        let made = std::process::Command::new("mkfifo")
            .arg(docs.join("p.md"))
            .status();
        assert!(made.expect("mkfifo runs").success());
        links.push("b");
    }
    for link in links {
        let mut rt = showing(&docs.join("a.md"));
        click(&mut rt, link);
        assert_eq!(
            failure(&rt).map(|(what, _)| what),
            Some(Message::OnlyMarkdown)
        );
        assert_eq!(rt.state.files.len(), 1);
    }
}

#[test]
fn no_file_changes() {
    let a = "\u{feff}[a](b.md#x) [b](c.md) [c](b.md#no) [d](no.md)\r\n  \r\n- [ ] x\t";
    let b = "* [a](a.md)\r\n\n# X  \n\n+ y\n\n\n";
    let docs = folder("bytes", &[("a.md", a), ("b.md", b), ("c.md", "")]);
    let looks = || {
        ["a.md", "b.md", "c.md"].map(|file| {
            let path = docs.join(file);
            let time = fs::metadata(&path).and_then(|found| found.modified());
            (fs::read(&path).expect("it reads"), time.expect("a time"))
        })
    };
    let before: [(Vec<u8>, SystemTime); 3] = looks();
    for mode in [Mode::Read, Mode::Edit, Mode::Source] {
        for link in ["a", "b", "c", "d"] {
            let mut rt = showing(&docs.join("a.md"));
            rt.state.file_modes.set(&docs.join("b.md"), mode);
            rt.state.file_modes.set(&docs.join("c.md"), mode);
            let place = place_of(&rt, link);
            click_once(&mut rt, place);
            click_again(&mut rt, place, 0.05, 0.0);
            settle(&mut rt);
            rt.update(|s, _| s.dialog = None);
            for mode in [Mode::Edit, Mode::Source, Mode::Read] {
                rt.update(move |s, tx| set_mode(s, tx, mode));
                settle(&mut rt);
            }
            assert!(!is_dirty(&rt), "{link}, {mode:?}");
            rt.update(edits::save);
            settle(&mut rt);
            assert_eq!(looks(), before, "{link}, {mode:?}");
        }
    }
}
