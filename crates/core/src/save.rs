//! Writes a document's text back to its file, byte for byte.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read, Seek, Write};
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

/// What it takes to put a new file in the place of an old one, which differs between systems. The
/// app passes the platform's way in.
#[derive(Clone, Copy, Debug)]
pub struct Replacer {
    /// Gives the new file, open at `new_path`, what `old` has besides its content. False when it
    /// cannot, so only writing `old` where it is keeps everything.
    pub carry_over: fn(old: &Path, new: &File, new_path: &Path) -> io::Result<bool>,
    /// Renames `new` over `old`, which exists.
    pub rename_over: fn(new: &Path, old: &Path) -> io::Result<()>,
}

impl Replacer {
    /// A plain rename, for files of the app's own, which have nothing besides their content.
    pub const PLAIN: Self = Self {
        carry_over: |_, _, _| Ok(true),
        rename_over: |new, old| fs::rename(new, old),
    };
}

/// Writes `text` to `path`, with the UTF-8 byte-order mark first when `has_bom`. See [`replace`]
/// for how the file is replaced.
///
/// # Errors
///
/// Fails as [`replace`] does.
pub fn write(path: &Path, has_bom: bool, text: &str, files: Replacer) -> Result<(), CoreError> {
    let bom: &[u8] = if has_bom { UTF8_BOM } else { &[] };
    replace(path, &[bom, text.as_bytes()], files)
}

/// Puts `parts`, one after the other, in the file at `path`. The bytes go to a new temporary file
/// beside it, which is flushed to disk and then renamed over it, so a failed write or a crash
/// leaves either the old file or the new one. A symbolic link stays a link and its target is
/// written. An existing file keeps its permissions, owner and attributes, and a read-only file is
/// not replaced.
///
/// A file that a new one cannot stand in for, because it has other hard links or its owner or
/// attributes cannot be given to another, is rewritten where it is, with the temporary file
/// holding the whole text until that has succeeded. A swap that fails is an error, never a reason
/// to rewrite.
///
/// # Errors
///
/// Fails when the file is read-only, or cannot be written or swapped. The old file is left whole.
/// If it could not be, because a rewrite could not be undone or a failed swap left no file, the
/// error names the file holding the text.
pub fn replace(path: &Path, parts: &[&[u8]], files: Replacer) -> Result<(), CoreError> {
    replace_file(path, parts, files).map_err(|source| CoreError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes `text` to `path`, a file of the app's own, creating its folder first if needed.
pub(crate) fn own_file(path: &Path, text: &str) -> Result<(), CoreError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|source| CoreError::Write {
            path: path.to_path_buf(),
            source,
        })?;
    }
    replace(path, &[text.as_bytes()], Replacer::PLAIN)
}

fn replace_file(path: &Path, parts: &[&[u8]], files: Replacer) -> io::Result<()> {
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
    let existed = permissions.is_some();
    let (temp, mut file) = create_temp(&target, existed)?;
    if let Err(err) = fill(&mut file, permissions, parts) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    // A new file that could not be examined or prepared is not left behind.
    let carried = existed
        && match (files.carry_over)(&target, &file, &temp) {
            Ok(carried) => carried,
            Err(err) => {
                drop(file);
                let _ = fs::remove_file(&temp);
                return Err(err);
            }
        };
    drop(file);
    if existed && !carried {
        // The copy's name is made durable before the file it stands for is touched.
        sync_folder(&temp);
        return rewrite(&target, &temp, parts);
    }
    let renamed = if existed {
        (files.rename_over)(&temp, &target)
    } else {
        fs::rename(&temp, &target)
    };
    match renamed {
        Ok(()) => {
            sync_folder(&target);
            Ok(())
        }
        Err(err) => Err(discard(err, &target, existed, &temp)),
    }
}

/// Ends a save that failed before writing into `target`: the temporary file goes, unless the
/// failure left no file at `target`, when it is all there is.
fn discard(err: io::Error, target: &Path, existed: bool, copy: &Path) -> io::Error {
    if existed && !target.exists() {
        return kept(&err, copy);
    }
    let _ = fs::remove_file(copy);
    err
}

/// `err`, saying that `copy` holds the text and is left there.
fn kept(err: &io::Error, copy: &Path) -> io::Error {
    // It may stand for a private file, under a folder's wider access.
    #[cfg(unix)]
    {
        let private = std::os::unix::fs::PermissionsExt::from_mode(0o600);
        let _ = fs::set_permissions(copy, private);
    }
    io::Error::new(
        err.kind(),
        format!("{err}; the whole text is in {}", copy.display()),
    )
}

/// Text that can be rewritten where it is.
trait Contents: Read + Write + Seek {
    fn set_length(&mut self, length: u64) -> io::Result<()>;
    fn sync(&mut self) -> io::Result<()>;
}

impl Contents for File {
    fn set_length(&mut self, length: u64) -> io::Result<()> {
        self.set_len(length)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.sync_all()
    }
}

/// A rewrite that failed, and whether it left something other than the old text behind.
#[derive(Debug)]
struct Unwritten {
    error: io::Error,
    damaged: bool,
}

/// Puts `new` in place of what `file` holds. When that fails, the old text is written back, which
/// needs no room the file did not have.
fn overwrite(file: &mut impl Contents, new: &[u8]) -> Result<(), Unwritten> {
    let mut old = Vec::new();
    file.read_to_end(&mut old).map_err(|error| Unwritten {
        error,
        damaged: false,
    })?;
    put(file, new).map_err(|error| Unwritten {
        error,
        damaged: put(file, &old).is_err(),
    })
}

/// Makes `text` all that `file` holds, on disk.
fn put(file: &mut impl Contents, text: &[u8]) -> io::Result<()> {
    file.rewind()?;
    file.write_all(text)?;
    file.set_length(text.len() as u64)?;
    file.sync()
}

/// Writes `parts` into `target` itself, which keeps everything it is besides its text. `copy`
/// already holds them, and stays only if `target` could not be left whole.
fn rewrite(target: &Path, copy: &Path, parts: &[&[u8]]) -> io::Result<()> {
    let mut file = match OpenOptions::new().read(true).write(true).open(target) {
        Ok(file) => file,
        Err(err) => return Err(discard(err, target, true, copy)),
    };
    match overwrite(&mut file, &parts.concat()) {
        Err(failed) if failed.damaged => Err(kept(&failed.error, copy)),
        result => {
            let _ = fs::remove_file(copy);
            result.map_err(|failed| failed.error)
        }
    }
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
fn fill(file: &mut File, permissions: Option<Permissions>, parts: &[&[u8]]) -> io::Result<()> {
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

    const FILES: Replacer = Replacer {
        carry_over: nagira_platform::carry_over,
        rename_over: nagira_platform::rename_over,
    };

    /// Saves as the app does.
    fn write(path: &Path, has_bom: bool, text: &str) -> Result<(), CoreError> {
        super::write(path, has_bom, text, FILES)
    }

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
    fn another_hard_link_to_the_file_sees_the_save() {
        let path = scratch("hard-link");
        let other = path.with_file_name("other.md");
        fs::write(&path, "old text, longer than the new").expect("write");
        fs::hard_link(&path, &other).expect("link");
        write(&path, false, "new").expect("saves");
        assert_eq!(fs::read(&other).expect("reads"), b"new");
        let entries = fs::read_dir(path.parent().expect("folder")).expect("lists");
        assert_eq!(entries.count(), 2, "no temporary file is left");
    }

    #[cfg(windows)]
    #[test]
    fn a_save_keeps_the_files_other_streams() {
        let path = scratch("stream");
        fs::write(&path, "old").expect("write");
        let stream = PathBuf::from(format!("{}:note", path.display()));
        fs::write(&stream, "kept").expect("write the stream");
        write(&path, false, "new").expect("saves");
        assert_eq!(fs::read(&path).expect("reads"), b"new");
        assert_eq!(fs::read(&stream).expect("reads the stream"), b"kept");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_save_keeps_extended_attributes_and_the_group() {
        use std::os::unix::fs::MetadataExt;
        let path = scratch("attributes");
        fs::write(&path, "old").expect("write");
        xattr::set(&path, "user.nagira", b"kept").expect("set an attribute");
        // A group of the user's that new files do not get.
        let status = fs::read_to_string("/proc/self/status").expect("status");
        let usual = fs::metadata(&path).expect("metadata").gid();
        let other = status
            .lines()
            .find_map(|line| line.strip_prefix("Groups:"))
            .and_then(|groups| {
                groups
                    .split_whitespace()
                    .filter_map(|group| group.parse().ok())
                    .find(|group| *group != usual)
            });
        if let Some(group) = other {
            std::os::unix::fs::chown(&path, None, Some(group)).expect("change the group");
        }
        write(&path, false, "new").expect("saves");
        let value = xattr::get(&path, "user.nagira").expect("reads the attribute");
        assert_eq!(value.as_deref(), Some(&b"kept"[..]));
        let gid = fs::metadata(&path).expect("metadata").gid();
        assert_eq!(gid, other.unwrap_or(usual));
    }

    /// A file on a disk that runs out of room once.
    struct Full {
        held: io::Cursor<Vec<u8>>,
        room: Option<usize>,
    }

    impl Read for Full {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.held.read(buf)
        }
    }

    impl Write for Full {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            match self.room {
                Some(0) => {
                    self.room = None;
                    Err(io::ErrorKind::StorageFull.into())
                }
                Some(room) => {
                    let written = self.held.write(&buf[..buf.len().min(room)])?;
                    self.room = Some(room - written);
                    Ok(written)
                }
                None => self.held.write(buf),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Full {
        fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
            self.held.seek(to)
        }
    }

    impl Contents for Full {
        fn set_length(&mut self, length: u64) -> io::Result<()> {
            self.held.get_mut().resize(length as usize, 0);
            Ok(())
        }

        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_rewrite_that_fails_part_way_puts_the_old_text_back() {
        let mut file = Full {
            held: io::Cursor::new(b"old text".to_vec()),
            room: Some(3),
        };
        let failed = overwrite(&mut file, b"a longer new text").unwrap_err();
        assert!(!failed.damaged);
        assert_eq!(file.held.into_inner(), b"old text");
    }

    /// The names in the folder holding `path`.
    fn entries(path: &Path) -> usize {
        fs::read_dir(path.parent().expect("folder"))
            .expect("lists")
            .count()
    }

    #[test]
    fn a_swap_that_fails_is_an_error_and_leaves_the_file_as_it_was() {
        let path = scratch("swap-fails");
        fs::write(&path, "kept").expect("write");
        let refusing = Replacer {
            rename_over: |_, _| Err(io::ErrorKind::PermissionDenied.into()),
            ..FILES
        };
        let err = super::write(&path, false, "lost", refusing).unwrap_err();
        assert!(matches!(err, CoreError::Write { .. }), "{err}");
        assert_eq!(fs::read(&path).expect("reads"), b"kept");
        assert_eq!(entries(&path), 1, "no temporary file is left");
    }

    #[test]
    fn a_swap_that_loses_the_file_keeps_the_new_text_and_says_where() {
        let path = scratch("swap-loses");
        fs::write(&path, "old").expect("write");
        let losing = Replacer {
            rename_over: |_, old| {
                fs::remove_file(old)?;
                Err(io::ErrorKind::Other.into())
            },
            ..FILES
        };
        let err = super::write(&path, false, "new", losing).unwrap_err();
        assert!(err.to_string().contains(".nagira-save"), "{err}");
        assert_eq!(entries(&path), 1, "the copy is kept");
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
