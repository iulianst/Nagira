//! The colors of the code on the page. A block of code is read when its row is built, and what its parts are is kept as
//! long as a built row has it. A frame reads code for a few milliseconds at most, and the next one goes on.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nagira_core::ByteRange;
use nagira_markdown::Piece;
use nagira_render::{Code, CodeSpan, Language};
use rune::tok;
use rune::{ColorSpan, El, Waker};

use crate::style::code_color;

/// How long a frame may read code. Its first block is read whatever it takes.
const TIME_IN_FRAME: Duration = Duration::from_millis(4);

/// After how many blocks read in a frame those go that no row has. A copy builds all rows of a selection, one after the
/// other, and the app can be still after it, with no frame to drop them.
const MOST_UNCHECKED: usize = 64;

/// What the parts of a block are.
type Kinds = Arc<[CodeSpan]>;

/// What the code on the page is, as long as a built row has it.
pub(crate) struct Colors {
    /// By language, then by the part of the code that gets colors. Building a row, which leaves the state as it is, adds
    /// to it.
    kept: RefCell<HashMap<Language, HashMap<Box<str>, Kept>>>,
    /// How many blocks were read since those that no row has were last dropped.
    unchecked: Cell<usize>,
    /// [`TIME_IN_FRAME`], except in tests.
    limit: Duration,
    /// How long this frame has read code.
    spent: Cell<Duration>,
    /// Whether this frame has read a block.
    has_read: Cell<bool>,
    /// Whether a block was left for the next frame.
    is_left: Cell<bool>,
    /// Makes the app draw a frame. `None` until the app has started.
    wake: Option<Waker>,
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

impl Default for Colors {
    fn default() -> Self {
        Self {
            kept: RefCell::default(),
            unchecked: Cell::default(),
            // No test depends on the clock.
            limit: if cfg!(test) {
                Duration::MAX
            } else {
                TIME_IN_FRAME
            },
            spent: Cell::default(),
            has_read: Cell::default(),
            is_left: Cell::default(),
            wake: None,
            #[cfg(test)]
            reads: Cell::default(),
        }
    }
}

/// Shows what is kept, as a waker cannot be shown.
impl fmt::Debug for Colors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Colors")
            .field("kept", &self.kept)
            .finish_non_exhaustive()
    }
}

impl Colors {
    /// Takes what makes the app draw a frame, for the blocks that are left.
    pub(crate) fn start(&mut self, wake: Waker) {
        self.wake = Some(wake);
    }

    /// Drops what no row has and nobody asked for since the last call, and starts the time again. Returns whether
    /// blocks were left, so that all rows have to be built again.
    pub(crate) fn next_frame(&mut self) -> bool {
        self.unchecked.set(0);
        // The mark goes in any case, so that it is only ever about the last frame.
        retain(self.kept.get_mut(), |kept| {
            kept.is_asked.take() || kept.has_row()
        });
        self.spent.set(Duration::ZERO);
        self.has_read.set(false);
        self.is_left.take()
    }

    /// What the parts of `code` are, read now if it is not kept. `None` if it is left for the next frame.
    pub(crate) fn get(&self, code: &Code) -> Option<Kinds> {
        let mut kept = self.kept.borrow_mut();
        let of_language = kept.entry(code.language()).or_default();
        if let Some(kept) = of_language.get(code.text()) {
            kept.is_asked.set(true);
            return Some(Arc::clone(&kept.kinds));
        }
        if self.has_read.replace(true) && self.spent.get() >= self.limit {
            self.leave();
            return None;
        }
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        let started = Instant::now();
        let kinds = Kinds::from(code.spans());
        self.spent.set(self.spent.get() + started.elapsed());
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
        Some(kinds)
    }

    /// Leaves a block for the next frame, which the app is woken for once.
    fn leave(&self) {
        if !self.is_left.replace(true)
            && let Some(wake) = &self.wake
        {
            wake();
        }
    }

    /// Gives `drawn` its colors. It shows the range `part` of the source of `code`.
    pub(crate) fn paint(
        &self,
        drawn: El,
        code: Option<&Code>,
        part: ByteRange,
        t: &tok::Theme,
    ) -> El {
        let Some((code, kinds)) = code.and_then(|code| Some((code, self.get(code)?))) else {
            return drawn;
        };
        let spans: Rc<[ColorSpan]> = code
            .placed(&kinds, part)
            .map(|span| ColorSpan::new(span.range.start, span.range.end, code_color(span.kind, t)))
            .collect();
        // The row holds the kinds, also when there are none, so that they are kept as long as it is built.
        drawn.color_spans_shared(spans).data(kinds)
    }

    /// Gives `drawn`, the field of `pieces[index]` of `text`, the colors of its part of the block. Only code and HTML have
    /// some.
    pub(crate) fn paint_piece(
        &self,
        drawn: El,
        text: &str,
        pieces: &[Piece],
        index: usize,
        t: &tok::Theme,
    ) -> El {
        let code = Code::of_piece(text, pieces, index);
        self.paint(drawn, code.as_ref(), pieces[index].content, t)
    }

    /// Reads the block that `pieces[index]` of `text` belongs to, if it is code or HTML and not kept.
    pub(crate) fn read_piece(&self, text: &str, pieces: &[Piece], index: usize) {
        if let Some(code) = Code::of_piece(text, pieces, index) {
            self.get(&code);
        }
    }
}

#[cfg(test)]
mod tests;
