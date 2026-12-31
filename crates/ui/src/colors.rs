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

/// The text of the page of Edit mode, and its pieces.
#[derive(Clone, Copy)]
pub(crate) struct PageText<'a> {
    /// Which page it is, and how often it changed. Another text always has another version.
    pub(crate) version: (u64, u64),
    pub(crate) text: &'a str,
    pub(crate) pieces: &'a [Piece],
}

/// The code of a block of the page of Edit mode.
struct Looked {
    version: (u64, u64),
    /// The first piece of the block.
    first: usize,
    code: Rc<Code>,
}

/// What the code on the page is, as long as a built row has it.
pub(crate) struct Colors {
    /// By language, then by the part of the code that gets colors. Building a row, which leaves the state as it is, adds
    /// to it.
    kept: RefCell<HashMap<Language, HashMap<Box<str>, Kept>>>,
    /// The block that was last looked through in this frame. All of its fields need its code, and no limit on time counts
    /// how long it takes to find it.
    looked: RefCell<Option<Looked>>,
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
    /// How many times a block was looked through for its code.
    #[cfg(test)]
    looks: Cell<usize>,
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
            looked: RefCell::default(),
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
            #[cfg(test)]
            looks: Cell::default(),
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
        *self.looked.get_mut() = None;
        // The mark goes in any case, so that it is only ever about the last frame.
        retain(self.kept.get_mut(), |kept| {
            kept.is_asked.take() || kept.has_row()
        });
        self.spent.set(Duration::ZERO);
        self.has_read.set(false);
        self.is_left.take()
    }

    /// Whether a block is left for the next frame.
    pub(crate) fn is_left(&self) -> bool {
        self.is_left.get()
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

    /// Gives `drawn`, the field of the piece at `index`, the colors of its part of the block. Only code and HTML have some.
    pub(crate) fn paint_piece(
        &self,
        drawn: El,
        of: PageText<'_>,
        index: usize,
        t: &tok::Theme,
    ) -> El {
        let code = self.code_of(of, index);
        self.paint(drawn, code.as_deref(), of.pieces[index].content, t)
    }

    /// Reads the block that the piece at `index` belongs to, if it is code or HTML and not kept.
    pub(crate) fn read_piece(&self, of: PageText<'_>, index: usize) {
        if let Some(code) = self.code_of(of, index) {
            self.get(&code);
        }
    }

    /// The code of the block that the piece at `index` belongs to. The fields of a block are built one after the other,
    /// so it is looked through once for all of them.
    fn code_of(&self, of: PageText<'_>, index: usize) -> Option<Rc<Code>> {
        let first = Code::first_piece(of.pieces, index)?;
        let mut looked = self.looked.borrow_mut();
        if let Some(looked) = &*looked
            && (looked.version, looked.first) == (of.version, first)
        {
            return Some(Rc::clone(&looked.code));
        }
        let code = Rc::new(Code::of_piece(of.text, of.pieces, first)?);
        #[cfg(test)]
        self.looks.set(self.looks.get() + 1);
        *looked = Some(Looked {
            version: of.version,
            first,
            code: Rc::clone(&code),
        });
        Some(code)
    }
}

#[cfg(test)]
mod tests;
