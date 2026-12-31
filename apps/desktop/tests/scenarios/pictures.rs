//! Compares pictures of the scenarios with approved ones. Graphics cards draw differently, so the approved ones are
//! outside the repository, on the one PC that they were made on.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;

use crate::NAMES;
use crate::folder::test_folder;
use crate::run::{Scenario, errors, name_of, run_with_picture};

/// The environment variable that names the folder with the approved pictures.
const FOLDER: &str = "NAGIRA_PICTURES";

/// How many scenarios are drawn at a time.
const AT_ONCE: usize = 8;

/// The folder that [`FOLDER`] names, or what is wrong with it.
fn approved_folder(named: Option<OsString>) -> Result<PathBuf, String> {
    let named = named.ok_or(format!("{FOLDER} names no folder with approved pictures"))?;
    let folder = PathBuf::from(named);
    if folder.is_dir() {
        Ok(folder)
    } else {
        Err(format!("{FOLDER}: {} is no folder", folder.display()))
    }
}

/// Compares `picture` with the approved `<name>.png`, byte for byte. If they differ or none is there, `picture` is kept
/// beside it as `<name>.new.png`, and what is wrong is returned. The approved one is only ever copied there by hand.
fn compare(folder: &Path, name: &str, picture: &[u8]) -> Option<String> {
    let approved = folder.join(format!("{name}.png"));
    let new = folder.join(format!("{name}.new.png"));
    let fault = match fs::read(&approved) {
        Ok(approved) if approved == picture => {
            // One from an earlier run would look like a change.
            return match fs::remove_file(&new) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    Some(format!("{}: {error}", new.display()))
                }
                _ => None,
            };
        }
        Ok(_) => "has changed".to_owned(),
        Err(error) if error.kind() == ErrorKind::NotFound => "is not approved yet".to_owned(),
        Err(error) => format!("cannot be read: {error}"),
    };
    let kept = match fs::write(&new, picture) {
        Ok(()) => format!("see {}", new.display()),
        Err(error) => format!("{}: {error}", new.display()),
    };
    Some(format!("{name}.png {fault}, {kept}"))
}

/// Draws the end of a scenario.
fn drawn(name: &str) -> Vec<u8> {
    let scenario = Scenario::read(name);
    let (done, picture) = run_with_picture(&scenario.before, &scenario.steps);
    assert_eq!(errors(&done.log), [""; 0], "{name}: errors");
    picture
}

#[test]
#[ignore = "graphics cards draw differently: only on the PC with the approved pictures"]
fn pictures() {
    let folder =
        approved_folder(std::env::var_os(FOLDER)).unwrap_or_else(|fault| panic!("{fault}"));
    let mut faults = Vec::new();
    for names in NAMES.chunks(AT_ONCE) {
        thread::scope(|scope| {
            let draw = |name: &'static str| (name, scope.spawn(move || drawn(name)));
            let runs: Vec<_> = names.iter().map(|name| draw(name)).collect();
            for (name, run) in runs {
                // One that fails keeps no other from being compared.
                faults.extend(match run.join() {
                    Ok(picture) => compare(&folder, &name_of(name), &picture),
                    Err(_) => Some(format!("{name} was not drawn, its panic is above")),
                });
            }
        });
    }
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}

#[test]
fn a_changed_picture_is_kept_beside_the_approved_one() {
    let folder = test_folder("pictures");
    let new = folder.join("a.new.png");
    let is_new = |picture: &[u8]| fs::read(&new).is_ok_and(|kept| kept == picture);

    let fault = compare(&folder, "a", b"one").expect("a fault");
    assert!(
        fault.starts_with("a.png is not approved yet, see "),
        "{fault}"
    );
    assert!(is_new(b"one"));

    fs::write(folder.join("a.png"), b"one").expect("an approved picture");
    let fault = compare(&folder, "a", b"two").expect("a fault");
    assert!(fault.starts_with("a.png has changed, see "), "{fault}");
    assert!(is_new(b"two"));

    assert_eq!(compare(&folder, "a", b"one"), None);
    assert!(!new.exists(), "one of an earlier run is left");
}

#[test]
fn an_approved_picture_is_never_written() {
    let folder = test_folder("pictures");
    let approved = folder.join("a.png");
    assert!(compare(&folder, "a", b"one").is_some());
    assert!(!approved.exists(), "a new picture approves itself");
    fs::write(&approved, b"one").expect("an approved picture");
    assert!(compare(&folder, "a", b"two").is_some());
    assert_eq!(fs::read(&approved).expect("the picture"), b"one");
}

#[test]
fn approved_pictures_need_a_folder_that_is_there() {
    let folder = test_folder("pictures");
    let missing = folder.join("missing");
    assert!(approved_folder(None).is_err());
    assert!(approved_folder(Some(missing.clone().into())).is_err());
    assert!(!missing.exists());
    assert_eq!(approved_folder(Some(folder.clone().into())), Ok(folder));
}
