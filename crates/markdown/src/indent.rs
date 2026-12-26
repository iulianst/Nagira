//! Walks the quote markers and indents at the start of a line, in columns, with tab stops of four.

use crate::pieces::Level;

/// The columns between two tab stops.
pub(crate) const TAB: usize = 4;

/// The columns of indent that make a line code, so one more than a marker can have before it.
pub(crate) const CODE_INDENT: usize = 4;

/// A place in a line, by byte and by column. A tab can be taken in part.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Walk<'a> {
    line: &'a [u8],
    at: usize,
    column: usize,
    /// The columns of the tab before `at` that are not taken yet.
    left: usize,
}

impl<'a> Walk<'a> {
    /// The start of `line`.
    pub(crate) fn new(line: &'a str) -> Self {
        Self {
            line: line.as_bytes(),
            at: 0,
            column: 0,
            left: 0,
        }
    }

    /// How many bytes were taken. A tab taken in part is not counted.
    pub(crate) fn bytes(self) -> usize {
        self.at - usize::from(self.left > 0)
    }

    pub(crate) fn column(self) -> usize {
        self.column
    }

    /// What was taken of `line`. The part of a tab that was taken is spaces.
    pub(crate) fn taken(self, line: &str) -> String {
        let mut whole = Walk::new(line);
        whole.go_to(self.bytes());
        [
            &line[..self.bytes()],
            &" ".repeat(self.column - whole.column),
        ]
        .concat()
    }

    /// What was taken of `line`, and then `new`. A tab that was taken in part stays, if `new` starts with as many
    /// spaces as are left of it.
    pub(crate) fn taken_with(self, line: &str, new: &str) -> String {
        match new.strip_prefix(&" ".repeat(self.left)) {
            Some(rest) if self.left > 0 => [&line[..self.at], rest].concat(),
            _ => self.taken(line) + new,
        }
    }

    /// What was taken of `line` from here to `end`. The parts of tabs are spaces.
    pub(crate) fn taken_to(self, end: Walk<'_>, line: &str) -> String {
        if end.at == self.at {
            return " ".repeat(end.column - self.column);
        }
        let mut whole = Walk::new(line);
        whole.go_to(end.bytes());
        [
            &" ".repeat(self.left),
            &line[self.at..end.bytes()],
            &" ".repeat(end.column - whole.column),
        ]
        .concat()
    }

    /// What is left of `line`. The part of a tab that is left is spaces.
    pub(crate) fn rest(self, line: &str) -> String {
        [&" ".repeat(self.left), &line[self.at..]].concat()
    }

    /// What is left of `line`, for a line that starts here. Tabs before `column`, and in the indent after it,
    /// are spaces: a tab is as wide as its place on the line says, and that changes.
    pub(crate) fn rest_in_spaces(mut self, line: &str, column: usize) -> String {
        let mut out = String::new();
        loop {
            let at = self.at;
            let is_space = self.left > 0 || matches!(self.line.get(at), Some(b' ' | b'\t'));
            if (!is_space && self.column >= column) || !self.step(true) {
                break;
            }
            let taken = line.get(at..self.at).unwrap_or_default();
            out.push_str(if is_space { " " } else { taken });
        }
        out + &self.rest(line)
    }

    /// Takes one column, if it is a space or part of a tab, or any character when `any` is set.
    fn step(&mut self, any: bool) -> bool {
        if self.left == 0 {
            match self.line.get(self.at) {
                Some(b'\t') => self.left = TAB - self.column % TAB,
                Some(b' ') => self.left = 1,
                Some(b'\r' | b'\n') | None => return false,
                Some(_) if any => self.left = 1,
                Some(_) => return false,
            }
            self.at += 1;
            // A place in a line is never inside a character.
            while self
                .line
                .get(self.at)
                .is_some_and(|byte| (0x80..0xC0).contains(byte))
            {
                self.at += 1;
            }
        }
        self.left -= 1;
        self.column += 1;
        true
    }

    /// Takes any characters up to `column`.
    pub(crate) fn go_to_column(&mut self, column: usize) {
        while self.column < column && self.step(true) {}
    }

    /// Whether a tab is taken in part.
    pub(crate) fn is_in_tab(self) -> bool {
        self.left > 0
    }

    /// The columns of a tab taken in part that are not taken yet.
    pub(crate) fn columns_left(self) -> usize {
        self.left
    }

    /// Which byte of the line byte `at` of [`Walk::rest`] is. One in a part of a tab is before that tab.
    pub(crate) fn place_in_rest(self, at: usize) -> usize {
        match at.checked_sub(self.left) {
            Some(at) => self.at + at,
            None => self.bytes(),
        }
    }

    /// Takes up to `columns` of indent. Returns how many there were.
    pub(crate) fn indent(&mut self, columns: usize) -> usize {
        (0..columns).take_while(|_| self.step(false)).count()
    }

    /// Takes everything before byte `end`.
    pub(crate) fn go_to(&mut self, end: usize) {
        while (self.at < end || self.left > 0) && self.step(true) {}
    }

    /// Takes the markers and indents of `levels`, up to the first one the line does not have. The
    /// markers of items are taken too when `opening` is set, for a line that items start on. Returns
    /// whether the line has all of them.
    pub(crate) fn levels(
        &mut self,
        levels: impl IntoIterator<Item = Level>,
        opening: bool,
    ) -> bool {
        levels.into_iter().all(|level| match level {
            Level::Quote => self.quote(),
            Level::Item(item) => (0..item.width).all(|_| self.step(opening)),
        })
    }

    /// Takes a `>`, with the indent before it and one space after it.
    fn quote(&mut self) -> bool {
        let mut walk = *self;
        walk.indent(CODE_INDENT - 1);
        if walk.left > 0 || walk.line.get(walk.at) != Some(&b'>') {
            return false;
        }
        walk.step(true);
        walk.indent(1);
        *self = walk;
        true
    }
}
