use super::*;
use std::fs;

fn scratch(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nagira-worker-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).expect("scratch folder");
    let path = dir.join("doc.md");
    fs::write(&path, text).expect("write");
    path
}

#[test]
fn a_file_changed_on_disk_is_seen_and_a_missing_one_is_not() {
    let path = scratch("disk", "first");
    let seen = |text: &str, has_bom| Seen::Text {
        text: text.to_owned(),
        has_bom,
    };
    let other = |bytes: &[u8]| Seen::Other(Some(bytes.to_vec()));
    let found = |expected| change_on_disk(&path, &[Arc::new(expected)]);
    let first = Some(seen("first", false));
    assert_eq!(found(seen("first", false)), None);
    assert_eq!(found(seen("first", true)), first);
    assert_eq!(found(seen("other", false)), first);
    assert_eq!(found(other(b"first")), first);
    let either = [seen("other", false), seen("first", false)].map(Arc::new);
    assert_eq!(change_on_disk(&path, &either), None);
    fs::write(&path, [0xff]).expect("write");
    assert_eq!(found(seen("first", false)), Some(other(&[0xff])));
    assert_eq!(found(other(&[0xff])), None);
    assert_eq!(found(other(&[0xfe])), Some(other(&[0xff])));
    fs::remove_file(&path).expect("remove");
    assert_eq!(found(seen("first", false)), None);
}

#[test]
fn only_what_is_no_text_comes_with_its_bytes() {
    let path = scratch("no-text", "text");
    assert!(read_source(&path).is_ok());
    fs::write(&path, b"\xffq").expect("write");
    let (error, bytes) = read_source(&path).expect_err("no text");
    assert!(matches!(error, CoreError::NotUtf8 { .. }));
    assert_eq!(bytes.as_deref(), Some(&b"\xffq"[..]));
    let folder = path.parent().expect("a folder");
    let (error, bytes) = read_source(folder).expect_err("a folder");
    assert!(matches!(error, CoreError::Read { .. }));
    assert_eq!(bytes, None);
}

#[test]
fn a_job_that_panics_still_answers_with_its_failure() {
    let path = PathBuf::from("doc.md");
    let save = Job::Save {
        path: path.clone(),
        write: Write {
            text: "a".to_owned(),
            has_bom: false,
            expected: Vec::new(),
            number: 3,
        },
        overwrite: false,
    };
    let done = guarded(save, |_| panic!("a bug in the job"));
    assert!(matches!(
        done,
        Done::Saved {
            number: 3,
            outcome: Saved::Failed(_),
            ..
        }
    ));
    let list = Job::List {
        path,
        files: Vec::new(),
    };
    let done = guarded(list, |_| panic!("a bug in the job"));
    assert!(matches!(done, Done::Stored(Err(_))));
}
