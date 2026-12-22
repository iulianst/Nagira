//! Writes a document's text back to its file, byte for byte.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::CoreError;

/// The UTF-8 byte-order mark, as the three bytes `EF BB BF`.
const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
/// How many taken temporary names are passed over before a save gives up.
const TEMP_ATTEMPTS: u32 = 16;
/// How much of a file's name its temporary file repeats.
const TEMP_NAME_BYTES: usize = 64;

/// Writes `text` to `path`, with the UTF-8 byte-order mark first when `has_bom`. See [`replace`]
/// for how the file is replaced.
///
/// # Errors
///
/// Fails as [`replace`] does. The old file is left whole.
pub fn write(path: &Path, has_bom: bool, text: &str) -> Result<(), CoreError> {
    let bom: &[u8] = if has_bom { UTF8_BOM } else { &[] };
    replace(path, &[bom, text.as_bytes()])
}

/// Puts `parts`, one after the other, in the file at `path`. The bytes go to a new temporary file
/// beside it, which is flushed to disk and then renamed over it, so a failed write or a crash
/// leaves either the old file or the new one. A symbolic link stays a link and its target is
/// written. The permissions of an existing file are kept, and a read-only file is not replaced.
///
/// # Errors
///
/// Fails when the file is read-only, or the temporary file cannot be written or put in place. The
/// old file is left whole.
pub fn replace(path: &Path, parts: &[&[u8]]) -> Result<(), CoreError> {
    replace_file(path, parts).map_err(|source| CoreError::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn replace_file(path: &Path, parts: &[&[u8]]) -> io::Result<()> {
    let target = link_target(path)?;
    let permissions = match fs::metadata(&target) {
        Ok(meta) if meta.permissions().readonly() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the file is read-only",
            ));
        }
        Ok(meta) => Some(meta.permissions()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let (temp, file) = create_temp(&target, permissions.is_some())?;
    let result = fill(file, permissions, parts).and_then(|()| fs::rename(&temp, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    } else {
        sync_folder(&target);
    }
    result
}

/// The file `path` names: what a symbolic link points to, or `path` itself.
fn link_target(path: &Path) -> io::Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::canonicalize(path),
        _ => Ok(path.to_path_buf()),
    }
}

/// Creates a new hidden file beside `target`. A name that is taken, by a file or by a link
/// planted there, is passed over, so nothing that exists is ever written through.
///
/// With `private`, only the owner can open the new file until it is given its permissions.
fn create_temp(target: &Path, private: bool) -> io::Result<(PathBuf, File)> {
    static SERIAL: AtomicU32 = AtomicU32::new(0);
    let name = target.file_name().unwrap_or(OsStr::new("document"));
    let name = name.to_string_lossy();
    let name = shortened(&name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    // Windows has no mode to create with: the file takes its folder's access rules.
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut attempts = 0;
    loop {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.subsec_nanos());
        let temp = target.with_file_name(format!(
            ".{name}.{}-{nanos:08x}-{serial}.nagira-save",
            std::process::id()
        ));
        match options.open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists && attempts < TEMP_ATTEMPTS => {
                attempts += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

/// The start of `name`, short enough that the temporary name built on it is one the file system
/// takes even when `name` itself is as long as it allows.
fn shortened(name: &str) -> &str {
    let mut end = name.len().min(TEMP_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

/// Gives the empty `file` its permissions, so private text is never readable by others, then
/// writes `parts` and flushes them to disk.
fn fill(mut file: File, permissions: Option<Permissions>, parts: &[&[u8]]) -> io::Result<()> {
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    for part in parts {
        file.write_all(part)?;
    }
    file.sync_all()
}

/// Flushes the folder of `target`, so the rename itself survives a power cut. Best effort: not
/// every system can open a folder this way.
fn sync_folder(target: &Path) {
    let folder = match target.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nagira-save-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch folder");
        dir.join("doc.md")
    }

    #[test]
    fn an_unedited_file_saves_to_the_same_bytes() {
        let bytes = [
            &[0xEF, 0xBB, 0xBF][..],
            b"# Title\r\n\nmixed endings\nno final newline   ",
        ]
        .concat();
        let path = scratch("identical");
        fs::write(&path, &bytes).expect("write");
        let source = Source::load(&path).expect("loads");
        write(&path, source.has_bom(), source.text()).expect("saves");
        assert_eq!(fs::read(&path).expect("reads"), bytes);
    }

    #[test]
    fn the_bom_is_written_only_when_the_file_had_one() {
        let path = scratch("bom-off");
        write(&path, false, "plain").expect("saves");
        assert_eq!(fs::read(&path).expect("reads"), b"plain");
        write(&path, true, "marked").expect("saves");
        assert_eq!(
            fs::read(&path).expect("reads"),
            [UTF8_BOM, b"marked"].concat()
        );
    }

    #[test]
    fn a_save_leaves_no_temporary_file_behind() {
        let path = scratch("no-temp");
        write(&path, false, "text").expect("saves");
        let entries: Vec<_> = fs::read_dir(path.parent().expect("folder"))
            .expect("lists")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(entries, [OsStr::new("doc.md")]);
    }

    #[test]
    fn a_failed_save_reports_the_path_and_keeps_the_old_file() {
        let path = scratch("failed");
        fs::write(&path, "kept").expect("write");
        let missing_folder = path.parent().expect("folder").join("gone").join("doc.md");
        let err = write(&missing_folder, false, "lost").unwrap_err();
        assert!(matches!(err, CoreError::Write { .. }), "{err}");
        assert_eq!(fs::read(&path).expect("reads"), b"kept");
    }

    #[test]
    fn a_file_planted_at_a_temporary_name_is_left_alone() {
        let path = scratch("planted");
        let planted = path.with_file_name(".doc.md.nagira-save");
        fs::write(&planted, "theirs").expect("write");
        write(&path, false, "mine").expect("saves");
        assert_eq!(fs::read(&planted).expect("reads"), b"theirs");
        assert_eq!(fs::read(&path).expect("reads"), b"mine");
    }

    #[test]
    fn a_file_with_a_very_long_name_can_be_saved() {
        let path = scratch("long").with_file_name(format!("{}.md", "é".repeat(120)));
        fs::write(&path, "old").expect("write");
        write(&path, false, "new").expect("saves");
        assert_eq!(fs::read(&path).expect("reads"), b"new");
    }

    #[test]
    fn a_read_only_file_is_not_replaced() {
        let path = scratch("read-only");
        fs::write(&path, "kept").expect("write");
        let mut permissions = fs::metadata(&path).expect("metadata").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions.clone()).expect("protect");
        let err = write(&path, false, "lost").unwrap_err();
        assert!(matches!(err, CoreError::Write { .. }), "{err}");
        assert_eq!(fs::read(&path).expect("reads"), b"kept");
    }

    /// Creating links needs a privilege on Windows; without it there is nothing to check.
    fn link(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, link);
        made.is_ok()
    }

    #[test]
    fn saving_a_link_writes_its_target_and_keeps_the_link() {
        let path = scratch("linked");
        let target = path.with_file_name("real.md");
        fs::write(&target, "old").expect("write");
        if !link(&target, &path) {
            return;
        }
        write(&path, false, "new").expect("saves");
        assert!(fs::symlink_metadata(&path).expect("metadata").is_symlink());
        assert_eq!(fs::read(&target).expect("reads"), b"new");
    }
}
