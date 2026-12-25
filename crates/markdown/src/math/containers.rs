//! Finds where the text of a line starts, behind the quote marks and indents of the containers around it.

use std::ops::Range;

/// A block quote or list item.
pub(super) enum Container {
    Quote,
    Item {
        marker: Range<usize>,
        /// How many columns the lines after its first one are indented.
        indent: usize,
    },
}

impl Container {
    /// The list item in `around` whose marker starts at `start`.
    pub(super) fn item(text: &str, around: &[Self], start: usize) -> Self {
        let bytes = text.as_bytes();
        let line = text[..start].rfind(['\n', '\r']).map_or(0, |at| at + 1);
        let before = Place::within(bytes, line, around);
        let digits = bytes[start..].iter().take_while(|b| b.is_ascii_digit());
        let marker = start..start + digits.count() + 1;

        let mut text = Place {
            at: marker.end,
            column: before.column + marker.len(),
            from: before.column + marker.len(),
        };
        text.skip_spaces(bytes);
        let is_blank = matches!(bytes.get(text.at), None | Some(b'\n' | b'\r'));
        // With more spaces the item starts with indented code.
        let spaces = match text.indent() {
            spaces @ 1..=4 if !is_blank => spaces,
            _ => 1,
        };
        Self::Item {
            indent: before.indent() + marker.len() + spaces,
            marker,
        }
    }
}

/// Where the text of the line at `start` begins, within `containers`. A line that goes on with a paragraph can leave
/// out their marks.
pub(super) fn text_start(text: &str, start: usize, containers: &[Container]) -> usize {
    Place::within(text.as_bytes(), start, containers).at
}

/// A place in a line that is not a space.
struct Place {
    at: usize,
    column: usize,
    /// The column that the spaces before it are counted from.
    from: usize,
}

impl Place {
    /// The first place in the line at `start` that is behind the marks and indents of `containers`.
    fn within(bytes: &[u8], start: usize, containers: &[Container]) -> Self {
        let mut place = Self {
            at: start,
            column: 0,
            from: 0,
        };
        place.skip_spaces(bytes);
        for container in containers {
            match container {
                Container::Quote if place.indent() <= 3 && bytes.get(place.at) == Some(&b'>') => {
                    place.at += 1;
                    place.column += 1;
                    // One space belongs to the mark. It can be a part of a tab.
                    let has_space = matches!(bytes.get(place.at), Some(b' ' | b'\t'));
                    place.from = place.column + usize::from(has_space);
                    place.skip_spaces(bytes);
                }
                // The item starts in this line.
                Container::Item { marker, indent } if marker.start == place.at => {
                    place.at = marker.end;
                    place.column += marker.len();
                    place.from += indent;
                    place.skip_spaces(bytes);
                }
                Container::Item { indent, .. } if place.indent() >= *indent => {
                    place.from += indent;
                }
                _ => break,
            }
        }
        place
    }

    fn indent(&self) -> usize {
        self.column.saturating_sub(self.from)
    }

    fn skip_spaces(&mut self, bytes: &[u8]) {
        while let Some(byte @ (b' ' | b'\t')) = bytes.get(self.at) {
            // A tab goes to the next column that divides by four.
            self.column += if *byte == b'\t' {
                4 - self.column % 4
            } else {
                1
            };
            self.at += 1;
        }
    }
}
