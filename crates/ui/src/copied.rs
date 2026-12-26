//! Copies the code of one block, and knows for how long that shows.

use nagira_core::BlockId;
use nagira_core::newline::{LineEnding, normalize};
use nagira_i18n::Message;
use nagira_render::{Item, Role};
use rune::{LiveRegion, Tx};

use crate::State;

/// How long a copy shows, in seconds.
const SHOWN_FOR: f64 = 2.0;

/// A block of code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CodeAt {
    /// The row of Read mode that starts here in the text.
    Item(u32),
    /// The block of Edit mode that starts with this piece.
    Block(BlockId),
}

/// The block that was copied last, for as long as it shows that.
#[derive(Debug, Default)]
pub(crate) struct Copied {
    /// The block, and the page that it is on.
    at: Option<(PageNumber, CodeAt)>,
    /// Until when, on the clock of the app.
    until: f64,
}

/// Which page is shown, of all that there were in Read mode and in Edit mode, and how many edits it had. A block of
/// another one, or after an edit, can have the same place.
type PageNumber = [u64; 3];

impl Copied {
    /// Lets go of the block when its time is over. Returns whether it did.
    pub(crate) fn is_over(&mut self, now: f64) -> bool {
        self.at.take_if(|_| self.until <= now).is_some()
    }
}

impl State {
    /// Whether the block at `at` shows that it was copied.
    pub(crate) fn is_copied(&self, at: CodeAt) -> bool {
        self.copied.at == Some((self.page_number(), at))
    }

    fn page_number(&self) -> PageNumber {
        let edits = self.page.as_ref().map_or(0, |page| page.edits);
        [self.items_revision, self.page_count, edits]
    }

    /// Shows for a while that the block at `at`, on this page, was copied.
    fn show_copied(&mut self, page: PageNumber, at: CodeAt, tx: &mut Tx) {
        let until = tx.clock() + SHOWN_FOR;
        self.copied = Copied {
            at: Some((page, at)),
            until,
        };
        tx.wake_at(until);
        tx.announce(self.localizer.text(Message::Copied), LiveRegion::Polite);
    }
}

/// Copies the code of a block, unless it is empty. The block shows it once the clipboard has the code. Text that is being
/// composed is written first, and is copied too.
pub(crate) fn copy_code(s: &mut State, tx: &mut Tx, at: CodeAt) {
    s.when_written(tx, move |s, tx| {
        let Some(code) = code_at(s, at).filter(|code| !code.is_empty()) else {
            return;
        };
        let page = s.page_number();
        tx.copy_then(code, move |s: &mut State, result, tx| {
            if result.is_ok() {
                s.show_copied(page, at, tx);
            }
        });
    });
}

/// The code of a block, with `\n` between its lines.
fn code_at(s: &State, at: CodeAt) -> Option<String> {
    match at {
        CodeAt::Item(start) => {
            let code = s.items.iter().find_map(|item| match item {
                Item::Row(row) if row.source.start == start && is_code(row.role) => Some(&row.text),
                _ => None,
            });
            code.map(|code| normalize(code, LineEnding::Lf))
        }
        CodeAt::Block(id) => {
            let (page, doc) = s.page.as_ref().zip(s.doc.as_ref())?;
            page.code_text(doc.text(), id)
        }
    }
}

fn is_code(role: Role) -> bool {
    matches!(role, Role::CodeBlock | Role::Diagram)
}

#[cfg(test)]
mod tests;
