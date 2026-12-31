//! Where the text of a field comes from. A place in it is only sometimes one in the document.

use nagira_core::ByteRange;
use nagira_render::Field;

/// Where the text of a field comes from. Its bytes are `usize` and those of the document `u32`. Only this goes from the
/// one to the other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Origin {
    /// It is the document from this byte on.
    Document(u32),
    /// It is no part of the document, as in an empty row. The caret of the document stays.
    Own,
}

impl Origin {
    /// Where byte `at` of the field is in the document.
    pub(super) fn place(self, at: usize) -> Option<u32> {
        match self {
            Self::Document(start) => Some(start + at as u32),
            Self::Own => None,
        }
    }

    /// Where these bytes of the field are in the document.
    pub(super) fn range(self, range: ByteRange) -> Option<ByteRange> {
        let ends = [range.start, range.end].map(|at| self.place(at as usize));
        Some(ByteRange::new(ends[0]?, ends[1]?))
    }

    /// Where all of the text of the field is in the document.
    pub(super) fn whole(self, field: &Field) -> Option<ByteRange> {
        self.range(ByteRange::new(0, field.text.len() as u32))
    }

    /// The byte of the field, which has `len` of them, that is at `place` in the document.
    pub(super) fn byte(self, place: u32, len: usize) -> Option<usize> {
        let Self::Document(start) = self else {
            return None;
        };
        let at = place.checked_sub(start)? as usize;
        (at <= len).then_some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_goes_there_and_back() {
        let field = Origin::Document(10);
        for (at, place) in [(0, 10), (2, 12), (5, 15)] {
            assert_eq!(field.place(at), Some(place));
            assert_eq!(field.byte(place, 5), Some(at));
            assert_eq!(Origin::Own.place(at), None);
            assert_eq!(Origin::Own.byte(place, 5), None);
        }
        assert_eq!(field.byte(9, 5), None);
        assert_eq!(field.byte(16, 5), None);
        assert_eq!(
            field.range(ByteRange::new(0, 5)),
            Some(ByteRange::new(10, 15))
        );
        assert_eq!(Origin::Own.range(ByteRange::new(0, 0)), None);
        assert_eq!(Origin::Own.byte(0, 0), None);
    }
}
