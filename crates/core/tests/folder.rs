//! The folders of tests go when their test ends, and no others do.

#[path = "common/folder.rs"]
mod folder;

use std::fs;
use std::panic;
use std::thread;

use folder::{TestFolder, test_folder};

#[test]
fn a_folder_goes_with_its_thread_also_after_a_panic() {
    for panics in [false, true] {
        let (sender, made) = std::sync::mpsc::channel();
        let test = thread::spawn(move || {
            let folders = ["a", "a", "b"].map(test_folder);
            for folder in &folders {
                assert_eq!(fs::read_dir(folder).expect("a folder").count(), 0);
                fs::create_dir(folder.join("in")).expect("a folder in it");
                fs::write(folder.join("in").join("a.md"), "a").expect("a file in it");
            }
            sender.send(folders).expect("the other thread waits");
            if panics {
                // Without the message that a panic of a test would print.
                panic::resume_unwind(Box::new("the test fails"));
            }
        });
        assert_eq!(test.join().is_err(), panics);
        let folders = made.recv().expect("the folders");
        assert_ne!(folders[0], folders[1], "each call gives a new one");
        assert!(folders.iter().all(|folder| !folder.exists()));
    }
}

#[test]
fn a_folder_that_was_there_before_stays_as_it_is() {
    let before = test_folder("before");
    fs::write(before.join("a.md"), "a").expect("a file in it");
    assert!(TestFolder::new(before.clone()).is_none());
    assert!(before.join("a.md").is_file());
}
