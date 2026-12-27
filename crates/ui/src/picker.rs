//! Opening a document on a phone. The system's picker hands over something to read, not a path,
//! so the document is shown read-only and is not listed.

use std::io::{self, Read};
use std::path::PathBuf;

use nagira_core::{CoreError, Source};
use nagira_i18n::Message;
use nagira_render::reading_items;
use rune::{FileDialogOptions, FileHandle, Tx};

use crate::files::Loaded;
use crate::io::Job;
use crate::mode::Mode;
use crate::{State, edits};

/// The largest file read: a video picked by mistake must not use up a phone's memory.
pub(crate) const LIMIT: usize = 64 << 20;

/// Shows the system's document picker. No filter: a phone reports Markdown files under several
/// types, and a filter would grey some of them out.
pub(crate) fn open(s: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: s.localizer.text(Message::OpenFile),
        ..Default::default()
    };
    tx.pick_file(options, |s: &mut State, result, tx| match result {
        Ok(Some(handle)) => {
            edits::supersede(s);
            let number = s.request.look_up();
            s.submit(tx, Job::Pick { handle, number });
        }
        Ok(None) => {}
        Err(err) => s.report(Message::OpenFailed, &err),
    });
}

/// Reads the picked document. Runs on the file worker.
pub(crate) fn read(handle: &FileHandle) -> Result<Loaded, CoreError> {
    let name = PathBuf::from(handle.name());
    let bytes = read_bytes(handle).map_err(|source| CoreError::Read {
        path: name.clone(),
        source,
    })?;
    let source = Source::from_bytes(&name, bytes)?;
    let text = source.text().to_owned();
    let items = reading_items(&text);
    Ok(Loaded {
        text,
        has_bom: source.has_bom(),
        items,
    })
}

fn read_bytes(handle: &FileHandle) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let beyond = u64::try_from(LIMIT).map_or(u64::MAX, |limit| limit + 1);
    handle.reader()?.take(beyond).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(io::Error::other("the file is larger than 64 MiB"));
    }
    Ok(bytes)
}

/// Shows the document read for request `number`, unless something else was asked for since. It
/// takes the place of the one shown, from its top.
pub(crate) fn picked(
    s: &mut State,
    tx: &mut Tx,
    number: u64,
    name: String,
    result: Result<Loaded, CoreError>,
) {
    if !s.request.is_found(number, None) {
        return;
    }
    match result {
        Ok(loaded) => {
            // No `Document`: with no path there is nothing to edit or save.
            s.doc = None;
            s.page = None;
            s.mode = Mode::Read;
            s.images.clear();
            s.formulas.clear();
            s.diagrams.clear();
            s.items = loaded.items;
            s.items_revision += 1;
            if let Some(phone) = &mut s.phone {
                phone.picked = Some(name);
            }
            tx.scroll_to_y("doc", 0.0);
        }
        Err(err) => s.report(Message::OpenFailed, &err),
    }
}
