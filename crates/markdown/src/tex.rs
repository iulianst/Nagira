//! TeX as a tree of parts, for the caret in a drawn formula. Each part and each box keeps its bytes, so an edit can
//! change one box and leave all else as it was written.
//!
//! The reader knows [`commands`] and nothing of how they are drawn. TeX that it does not understand it refuses as a
//! whole.

mod commands;
mod edit;
mod read;
mod scan;
#[cfg(test)]
mod tests;

use nagira_core::ByteRange;

pub use commands::commands;
pub use edit::{
    Deletion, GridEdit, Script, TexEdited, begin_name, change_grid, delete, delete_part, fraction,
    insert, script, type_sign,
};

use read::Reader;

/// TeX as parts. Each byte belongs to one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tex {
    parts: Vec<Part>,
    boxes: Vec<TexBox>,
    /// The places in the order of the source.
    stops: Vec<Stop>,
}

/// The number of a [`Part`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PartId(u32);

/// The number of a [`TexBox`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct BoxId(u32);

/// A piece of TeX that stands in a box.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Part {
    /// All of its bytes, those of its boxes too.
    pub range: ByteRange,
    /// What it is.
    pub kind: PartKind,
    /// The box that it is in.
    pub within: BoxId,
    /// Its own boxes, in the order of the source.
    pub boxes: Vec<BoxId>,
}

/// What a [`Part`] is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PartKind {
    /// A letter, digit or sign, or a command for one, with its `\limits`, and `\big` with its bracket.
    Sign,
    /// Blanks and comments, or a command such as `\,`.
    Space,
    /// A command for all that follows, such as `\displaystyle`.
    Switch,
    /// `^`, `_` and `'`, after what they stand at.
    Scripts,
    /// A command with boxes, a group, `\left…\right`, or a grid such as a matrix.
    Built,
    /// One piece for the caret, such as `\ce{…}`, `\color{red}{x}` or an environment that is no grid.
    Whole,
}

/// A box of a [`Part`], or the one that has all of the TeX.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TexBox {
    /// Without its braces.
    pub range: ByteRange,
    /// What it is for.
    pub name: BoxName,
    /// Whether it has text, as in `\text`, and not signs of a formula.
    pub is_text: bool,
    /// What is in it, without gaps.
    pub parts: Vec<PartId>,
    /// Whether it is one sign or command without braces, as in `x^2`.
    pub is_bare: bool,
}

/// What a [`TexBox`] is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoxName {
    /// The box that has all of the TeX.
    All,
    /// The upper box of a fraction.
    Numerator,
    /// The lower box of a fraction.
    Denominator,
    /// What is after a `^`.
    Power,
    /// What is after a `_`.
    Index,
    /// What a root is taken of.
    Root,
    /// Which root it is: the 3 of a cube root.
    RootIndex,
    /// What is over a sign or an arrow.
    Above,
    /// What is under a sign or an arrow.
    Below,
    /// What is between brackets that belong to a command.
    Brackets,
    /// Words, as in `\text`.
    Text,
    /// The letters of a font such as `\mathbf`, or of the name of a function.
    Letters,
    /// A cell of a matrix or of another grid.
    Cell {
        /// The number of its row, from 0 on.
        row: u32,
        /// The number of its column, from 0 on.
        column: u32,
    },
    /// Any other box, such as the one below a hat, or braces by themselves.
    Group,
}

/// Where the caret can be. A byte alone does not say it: byte 3 of `x^2` is in the power, and behind it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Place {
    /// The byte that the caret is before.
    pub at: u32,
    /// The box that it is in.
    pub within: BoxId,
}

/// A place, and whether its box begins or ends there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stop {
    place: Place,
    is_first: bool,
    is_last: bool,
}

impl PartId {
    /// Its place in [`Tex::parts`].
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl BoxId {
    /// The box that has all of the TeX.
    pub const ALL: Self = Self(0);

    /// Its place in [`Tex::boxes`].
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl Tex {
    /// Reads all of `tex`. `None` for TeX that the reader does not understand.
    #[must_use]
    pub fn read(tex: &str) -> Option<Self> {
        Reader::read(tex)
    }

    /// The parts in the order of their ids, which is the one of the source.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The boxes in the order of their ids, which is the one of the source. The first box is all of it.
    #[must_use]
    pub fn boxes(&self) -> &[TexBox] {
        &self.boxes
    }

    /// Each place of the caret, in the order of the source.
    ///
    /// Blanks and comments make none of their own: the place is before them. A blank within `\text` can be seen, so
    /// there is one behind it too.
    pub fn places(&self) -> impl Iterator<Item = Place> {
        self.stops.iter().map(|stop| stop.place)
    }

    /// The place after `place`. `None` at the end, and for what is no place of this TeX.
    #[must_use]
    pub fn next(&self, place: Place) -> Option<Place> {
        let stop = self.stops.get(self.position(place)? + 1)?;
        Some(stop.place)
    }

    /// The place before `place`. `None` at the start, and for what is no place of this TeX.
    #[must_use]
    pub fn previous(&self, place: Place) -> Option<Place> {
        let before = self.position(place)?.checked_sub(1)?;
        Some(self.stops[before].place)
    }

    /// The start of the next box, or the end of the one before. `None` if there is none, and for what is no place of
    /// this TeX.
    #[must_use]
    pub fn next_box(&self, place: Place, forward: bool) -> Option<Place> {
        let at = self.position(place)?;
        let stop = if forward {
            self.stops[at + 1..].iter().find(|stop| stop.is_first)
        } else {
            self.stops[..at].iter().rfind(|stop| stop.is_last)
        };
        stop.map(|stop| stop.place)
    }

    /// Where `place` is in `stops`. They are sorted by their bytes, and at one byte there are only a few.
    fn position(&self, place: Place) -> Option<usize> {
        let first = self.stops.partition_point(|stop| stop.place.at < place.at);
        let at_byte = self.stops[first..].iter();
        let mut at_byte = at_byte.take_while(|stop| stop.place.at == place.at);
        at_byte
            .position(|stop| stop.place == place)
            .map(|index| first + index)
    }
}
