//! Which programs have a file open, as Windows tells an installer that wants to replace it.

#![allow(unsafe_code)]

use std::fmt::Write as _;

use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};

/// How often the list is asked for again when more programs opened the file in between.
const TRIES: usize = 3;

/// A session of the Restart Manager, which ends when this is dropped.
struct Session(u32);

impl Session {
    fn start() -> Result<Self, u32> {
        let mut handle = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: `handle` is a valid place for the handle, and `key` has the documented length.
        let code = unsafe { RmStartSession(&raw mut handle, 0, key.as_mut_ptr()) };
        done(code).map(|()| Self(handle))
    }

    /// Asks about `files`, which are NUL-terminated paths.
    fn register(&self, files: &[Vec<u16>]) -> Result<(), u32> {
        let paths: Vec<_> = files.iter().map(Vec::as_ptr).collect();
        // SAFETY: `paths` has as many NUL-terminated strings as is said, and all outlive the call. No
        // programs or services are given, so their lists can be null.
        done(unsafe {
            RmRegisterResources(
                self.0,
                paths.len() as u32,
                paths.as_ptr(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
            )
        })
    }

    fn list(&self) -> Result<Vec<RM_PROCESS_INFO>, u32> {
        let mut found = vec![RM_PROCESS_INFO::default(); 8];
        for _ in 0..TRIES {
            let (mut needed, mut count, mut reasons) = (0, found.len() as u32, 0);
            // SAFETY: `found` has room for `count` entries, and the others are valid places for a number.
            let code = unsafe {
                RmGetList(
                    self.0,
                    &raw mut needed,
                    &raw mut count,
                    found.as_mut_ptr(),
                    &raw mut reasons,
                )
            };
            if code == ERROR_MORE_DATA {
                found.resize(needed as usize, RM_PROCESS_INFO::default());
                continue;
            }
            done(code)?;
            found.truncate(count as usize);
            return Ok(found);
        }
        Err(ERROR_MORE_DATA)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the session was started and is ended only here.
        unsafe { RmEndSession(self.0) };
    }
}

fn done(code: u32) -> Result<(), u32> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(code)
    }
}

/// The programs that have one of `files` open, by name and process number, or why they are not known.
/// `files` are NUL-terminated paths. Windows leaves out the system's own drivers, as of a virus scanner.
pub(crate) fn describe(files: &[Vec<u16>]) -> String {
    let found = Session::start().and_then(|session| {
        session.register(files)?;
        session.list()
    });
    let found = match found {
        Ok(found) if found.is_empty() => return "no program that Windows knows of".to_owned(),
        Ok(found) => found,
        Err(code) => return format!("unknown programs (error {code} asking Windows)"),
    };
    let mut out = String::new();
    for info in found {
        let length = info.strAppName.iter().position(|&unit| unit == 0);
        let name = &info.strAppName[..length.unwrap_or(info.strAppName.len())];
        let name = String::from_utf16_lossy(name);
        let separator = if out.is_empty() { "" } else { ", " };
        // Writing to a string cannot fail.
        let _ = write!(
            out,
            "{separator}{name} (process {})",
            info.Process.dwProcessId
        );
    }
    out
}
