//! Copies the code of one block, and knows for how long that shows.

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
}

/// The block that was copied last, for as long as it shows that.
#[derive(Debug, Default)]
pub(crate) struct Copied {
    /// The block, and the page that it is on.
    at: Option<(PageNumber, CodeAt)>,
    /// Until when, on the clock of the app.
    until: f64,
}

/// Which page is shown, of all that there were in Read mode and in Edit mode. A block of another one can have the same
/// place.
type PageNumber = [u64; 2];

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
        [self.items_revision, self.page_count]
    }
}

/// Copies the code of a block, unless it is empty. The block shows it once the clipboard has the code.
pub(crate) fn copy_code(s: &mut State, tx: &mut Tx, at: CodeAt) {
    let Some(code) = code_at(s, at).filter(|code| !code.is_empty()) else {
        return;
    };
    let page = s.page_number();
    tx.copy_then(code, move |s: &mut State, result, tx| {
        if result.is_err() {
            return;
        }
        let until = tx.clock() + SHOWN_FOR;
        s.copied = Copied {
            at: Some((page, at)),
            until,
        };
        tx.wake_at(until);
        tx.announce(s.localizer.text(Message::Copied), LiveRegion::Polite);
    });
}

/// The code of a block, with `\n` between its lines.
fn code_at(s: &State, at: CodeAt) -> Option<String> {
    let CodeAt::Item(start) = at;
    let code = s.items.iter().find_map(|item| match item {
        Item::Row(row) if row.source.start == start && is_code(row.role) => Some(&row.text),
        _ => None,
    });
    code.map(|code| normalize(code, LineEnding::Lf))
}

fn is_code(role: Role) -> bool {
    matches!(role, Role::CodeBlock | Role::Diagram)
}

#[cfg(test)]
mod tests;
