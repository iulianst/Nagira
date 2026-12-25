//! The colors of the code on the page. A block of code is read when its row is built, and what its parts are is kept as
//! long as a built row has it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use nagira_core::ByteRange;
use nagira_render::{Code, CodeSpan, Language};
use rune::tok;
use rune::{ColorSpan, El};

use crate::style::code_color;

/// After how many blocks read in a frame those go that no row has. A copy builds all rows of a selection, one after the
/// other, and the app can be still after it, with no frame to drop them.
const MOST_UNCHECKED: usize = 64;

/// What the parts of a block are.
type Kinds = Arc<[CodeSpan]>;

/// What the code on the page is, as long as a built row has it.
#[derive(Debug, Default)]
pub(crate) struct Colors {
    /// By language, then by the part of the code that gets colors. Building a row, which leaves the state as it is, adds
    /// to it.
    kept: RefCell<HashMap<Language, HashMap<Box<str>, Kept>>>,
    /// How many blocks were read since those that no row has were last dropped.
    unchecked: Cell<usize>,
    /// How many blocks were read.
    #[cfg(test)]
    reads: Cell<usize>,
}

#[derive(Debug)]
struct Kept {
    /// The rows that show the block hold it too.
    kinds: Kinds,
    /// Whether it was asked for since the last frame.
    is_asked: Cell<bool>,
}

impl Kept {
    fn has_row(&self) -> bool {
        Arc::strong_count(&self.kinds) > 1
    }
}

/// Drops the blocks that are not to stay, and the languages without one.
fn retain(kept: &mut HashMap<Language, HashMap<Box<str>, Kept>>, stays: impl Fn(&Kept) -> bool) {
    kept.retain(|_, of_language| {
        of_language.retain(|_, kept| stays(kept));
        !of_language.is_empty()
    });
}

impl Colors {
    /// Drops what no row has and nobody asked for since the last call.
    pub(crate) fn next_frame(&mut self) {
        self.unchecked.set(0);
        // The mark goes in any case, so that it is only ever about the last frame.
        retain(self.kept.get_mut(), |kept| {
            kept.is_asked.take() || kept.has_row()
        });
    }

    /// What the parts of `code` are, read now if it is not kept.
    pub(crate) fn get(&self, code: &Code) -> Kinds {
        let mut kept = self.kept.borrow_mut();
        let of_language = kept.entry(code.language()).or_default();
        if let Some(kept) = of_language.get(code.text()) {
            kept.is_asked.set(true);
            return Arc::clone(&kept.kinds);
        }
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        let kinds = Kinds::from(code.spans());
        let read = Kept {
            kinds: Arc::clone(&kinds),
            is_asked: Cell::new(true),
        };
        of_language.insert(code.text().into(), read);
        self.unchecked.set(self.unchecked.get() + 1);
        if self.unchecked.get() == MOST_UNCHECKED {
            self.unchecked.set(0);
            // This block stays, as `kinds` counts for a row.
            retain(&mut kept, Kept::has_row);
        }
        kinds
    }

    /// Gives `drawn` its colors. It shows the range `part` of the source of `code`.
    pub(crate) fn paint(
        &self,
        drawn: El,
        code: Option<&Code>,
        part: ByteRange,
        t: &tok::Theme,
    ) -> El {
        let Some(code) = code else {
            return drawn;
        };
        let kinds = self.get(code);
        let spans: Rc<[ColorSpan]> = code
            .placed(&kinds, part)
            .map(|span| ColorSpan::new(span.range.start, span.range.end, code_color(span.kind, t)))
            .collect();
        // The row holds the kinds, also when there are none, so that they are kept as long as it is built.
        drawn.color_spans_shared(spans).data(kinds)
    }
}

#[cfg(test)]
mod tests;
