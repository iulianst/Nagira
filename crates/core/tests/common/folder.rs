//! Folders for the files of a test, which are gone when it ends. The other crates name this file by its path.

use std::cell::RefCell;
use std::fs;
use std::io::ErrorKind;
use std::iter;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};

thread_local! {
    /// The folders of this thread. Each test runs in one of its own, which drops them when it ends, also after a panic.
    static FOLDERS: RefCell<Vec<TestFolder>> = const { RefCell::new(Vec::new()) };
}

/// A folder that is deleted when this is dropped.
pub struct TestFolder(PathBuf);

impl TestFolder {
    /// Makes `path` a folder. `None` if something is there: that belongs to someone else, and must not be deleted.
    pub fn new(path: PathBuf) -> Option<Self> {
        match fs::create_dir(&path) {
            Ok(()) => Some(Self(path)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => None,
            Err(error) => panic!("no folder {}: {error}", path.display()),
        }
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A panic here would end the tests of all other threads too, so an error leaves the folder.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A new and empty folder, which is deleted with all that is in it when the thread that asks for it ends. `name` helps
/// to find it when a test was killed and left it.
pub fn test_folder(name: &str) -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let next = || {
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("nagira-{}-{count}-{name}", process::id()))
    };
    // An earlier process can have had the same number and left its folders.
    let folder = iter::repeat_with(next).find_map(TestFolder::new);
    let folder = folder.expect("a free name");
    let path = folder.0.clone();
    FOLDERS.with_borrow_mut(|folders| folders.push(folder));
    path
}
