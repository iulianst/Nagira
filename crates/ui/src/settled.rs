//! Whether the app has anything left to do.

use crate::State;
use crate::document::Document;

/// Whether nothing is under way: no file is read or written, nothing waits for that, and all that the page asked for is
/// drawn and loaded. A run without a window waits for it before it looks at the page. What the watch on the shown file
/// could still tell is not waited for.
#[must_use]
pub fn is_settled(s: &State) -> bool {
    let is_saving = s.doc.as_ref().is_some_and(Document::is_saving) || s.save_again.is_some();
    let is_page_asking = s.formulas.is_asking()
        || s.formulas.is_due()
        || s.diagrams.is_asking()
        || s.images.is_asking()
        || s.colors.is_left();
    s.is_file_work_done() && !is_saving && s.request.is_empty() && !is_page_asking
}
