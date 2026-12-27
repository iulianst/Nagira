//! Reads an environment such as a matrix, with its cells.

use super::{End, Reader};
use crate::tex::commands::{is_environment, is_grid};
use crate::tex::scan::{Scanner, is_blank};
use crate::tex::{BoxName, PartId, PartKind};

impl<'a> Reader<'a> {
    /// Reads an environment from behind its `\begin`. In a grid each cell is a box. All others are one piece, and their
    /// cells are read only to refuse what the reader does not understand. So is an `array` with lines, and a grid with a
    /// `\cr` or with a command that is of its rows.
    pub(super) fn read_environment(&mut self, part: PartId) -> Option<PartKind> {
        let start = self.scan.at;
        let name = self.take_environment()?;
        let mut has_cells = is_grid(name) && (name != "array" || self.take_columns());
        let kept = (self.parts.len(), self.boxes.len(), self.stops.len());
        let mut cells = Vec::new();
        let (mut row, mut column) = (0, 0);
        loop {
            self.skip_blanks_before_cell();
            cells.push(self.read_box(BoxName::Cell { row, column }, false, End::Cell)?);
            if self.scan.take('&') {
                column += 1;
                continue;
            }
            match self.scan.take_command()? {
                r"\end" => break,
                r"\\" => self.scan.take_gap()?,
                _ => has_cells = false,
            }
            (row, column) = (row + 1, 0);
            let behind = self.scan.at;
            self.scan.skip_blanks();
            // The engine has no row there, but for the small matrix it has.
            if name != "smallmatrix" && self.scan.command_ahead() == Some(r"\end") {
                self.scan.take_command();
                break;
            }
            self.scan.at = behind;
        }
        if self.take_environment()? != name {
            return None;
        }
        if has_cells && !is_of_rows(&self.scan.tex[start..self.scan.at]) {
            self.parts[part.index()].boxes = cells;
            return Some(PartKind::Built);
        }
        self.parts.truncate(kept.0);
        self.boxes.truncate(kept.1);
        self.stops.truncate(kept.2);
        Some(PartKind::Whole)
    }

    /// Goes over the blanks and comments before a cell. They are not of it, so the caret in an empty one is behind them.
    /// But the line break before the `\end` stays behind the last cell.
    fn skip_blanks_before_cell(&mut self) {
        let mut start = self.scan.at;
        self.scan.skip_blanks_of_name();
        while self.scan.next() == Some('%') {
            self.scan.skip_comment();
            start = self.scan.at;
            self.scan.skip_blanks_of_name();
        }
        let blanks = &self.scan.tex[start..self.scan.at];
        if self.scan.command_ahead() == Some(r"\end")
            && let Some(line_break) = blanks.find(['\r', '\n'])
        {
            self.scan.at = start + line_break;
        }
    }

    /// Reads the name of an environment with its braces.
    fn take_environment(&mut self) -> Option<&'a str> {
        self.scan.skip_blanks();
        let name = self.scan.take_braces()?;
        is_environment(name).then_some(name)
    }

    /// Reads the letters for the columns of an `array`, such as `{lcr}`. If there is something else, such as a line, it
    /// reads nothing.
    fn take_columns(&mut self) -> bool {
        let start = self.scan.at;
        self.scan.skip_blanks();
        let is_letter = |sign| matches!(sign, 'l' | 'c' | 'r');
        let columns = self.scan.take_braces().filter(|columns| {
            columns.contains(is_letter)
                && columns
                    .chars()
                    .all(|sign| is_letter(sign) || is_blank(sign))
        });
        if columns.is_none() {
            self.scan.at = start;
        }
        columns.is_some()
    }
}

/// Whether the engine can have other cells for `tex` than what is written, also for a piece that is not taken apart.
/// Chemistry is a macro there: what it makes can be nothing, and a `\\` or `&` in it is one of the grid. And nothing can
/// be behind a `\notag` in its row.
fn is_of_rows(tex: &str) -> bool {
    let mut scan = Scanner::new(tex);
    while let Some(sign) = scan.next() {
        if sign == '%' {
            scan.skip_comment();
        } else if let Some(name) = scan.take_command() {
            let is_of_rows = match name {
                r"\notag" | r"\nonumber" => true,
                r"\ce" | r"\pu" => {
                    scan.skip_blanks();
                    !take_plain_chemistry(&mut scan)
                }
                _ => false,
            };
            if is_of_rows {
                return true;
            }
        } else {
            scan.at += sign.len_utf8();
        }
    }
    false
}

/// Reads the chemistry in the braces that are next, with those in them. Says whether the engine surely draws something for
/// it, and nothing but signs of one cell. If not, it can stop anywhere.
fn take_plain_chemistry(scan: &mut Scanner<'_>) -> bool {
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || " +-=<>^_(){}[].,*/".contains(sign);
    if !scan.take('{') || !scan.next().is_some_and(|sign| sign.is_ascii_alphanumeric()) {
        return false;
    }
    let mut depth = 1;
    while let Some(sign) = scan.next().filter(|&sign| is_plain(sign)) {
        scan.take(sign);
        match sign {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return true;
        }
    }
    false
}
