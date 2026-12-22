use super::helpers::*;
use crate::changes::*;
use crate::files::*;
use crate::*;
use nagira_core::open_files::OpenFile;
use rune::Runtime;
use rune::Waker;
use std::fs;
use std::sync::mpsc;
use std::time::Duration;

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
    let (woken, wakes) = mpsc::channel();
    let wake: Waker = Arc::new(move || {
        let _ = woken.send(());
    });
    setup(&mut rt.state, wake);
    rt.drop_files(vec![second_file.clone()], Some((400.0, 300.0)));
    rt.frame(0.0);
    // The path is resolved and the file read on the worker, which wakes the app after each.
    while rt.state.active != Some(1) {
        wakes
            .recv_timeout(Duration::from_secs(10))
            .expect("the dropped file is shown");
        rt.update(|s, tx| {
            poll(s, 0.0, tx);
        });
    }
    settle(&mut rt);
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
