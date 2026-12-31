//! A formula that is edited: its TeX as it shows, and what an edit of that makes of the document.

mod both;
mod new;
mod source;

use std::ops::Range;

use nagira_core::newline::{LineEnding, normalize};
use nagira_core::{ByteRange, Replacement};

use super::shown::{MarkKind, marks};
use super::signs::{Around, Form, Tex};
use super::{CellSpot, Edited, Kept, Spot, delete, insert};
use crate::inline::{InlineKind, Signs, inlines};
use crate::pieces::{PieceKind, line_end, line_start};
use crate::table::{Cell, Grid};
use both::No;
use new::as_one;
use source::{Difference, Source};

pub use new::write_new;

/// A formula in a paragraph, a heading, a cell or a `math` block. Its TeX is without what quotes and items put before
/// its lines, with `|` for the `\|` of a cell, and without an empty first and last line between signs.
#[derive(Clone, Debug)]
pub struct FormulaSpot<'a> {
    at: Spot<'a>,
    /// The cell that it is in.
    cell: Option<CellSpot<'a>>,
    /// Where it is, with its signs: in the text of the cell, or in the document. For a `math` block it is the code.
    place: Range<usize>,
    /// The signs around it. A `math` block has none.
    signs: Option<Signs>,
    source: Source,
}

/// What an edit of the TeX of a formula does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Written {
    /// The document changes, or stays as it is while something waits. Then `now`, the TeX that the document has, is
    /// behind the one that was given.
    Edited {
        /// The change.
        edited: Edited,
        /// The TeX of the formula after it.
        now: String,
        /// The TeX to show from now on, with what waits, and the caret in it. It is there if that is not the one that was
        /// given: line breaks became spaces, or spaces at the start of a line went where they are not read.
        shown: Option<(String, usize)>,
    },
    /// Nothing is left but what waits. The formula goes with its signs, or none is made.
    Emptied(Edited),
    /// No signs hold the TeX there.
    Refused,
}

impl Written {
    fn new(edited: Edited, now: String) -> Self {
        Self::Edited {
            edited,
            now,
            shown: None,
        }
    }

    /// The edit that wrote `form` in the piece of `at`, for the TeX and caret `given`.
    fn of(mut edited: Edited, form: &Form, at: Spot<'_>, given: (&str, usize)) -> Self {
        let now = Source::new(&form.source, at.piece(), Some(form.signs));
        let joined = form.joined.as_ref().map(Tex::shown);
        let (tex, caret) = joined.as_ref().map_or(given, |(tex, caret)| (tex, *caret));
        let shown = with_starts_of(tex, caret, &now).map(|(tex, caret, ahead)| {
            edited.caret += ahead as u32;
            (tex, caret)
        });
        let shown = shown.or(joined);
        Self::Edited {
            edited,
            now: now.tex,
            shown,
        }
    }
}

impl<'a> FormulaSpot<'a> {
    /// The formula `index` of the piece of `at`, or of the cell `cell` of the grid of that table. `None` if there is
    /// none, or if the piece is a `math` block that is not shown as a formula.
    #[must_use]
    pub fn new(at: Spot<'a>, cell: Option<(&'a Grid, Cell)>, index: usize) -> Option<Self> {
        let piece = at.piece();
        if piece.is_math(at.text) {
            let place = usize_range(piece.content);
            return (index == 0).then(|| Self {
                source: Source::new(&at.text[place.clone()], piece, None),
                at,
                cell: None,
                place,
                signs: None,
            });
        }
        let cell = cell.map(|(grid, cell)| CellSpot::new(at, grid, cell));
        let inner = cell.as_ref().map_or(at, CellSpot::spot);
        let inlines = inlines(inner.text, inner.piece(), &inner.split.definitions);
        let mut formulas = inlines.into_iter().filter_map(|inline| match inline.kind {
            InlineKind::Math { signs, .. } => Some((usize_range(inline.range), signs)),
            _ => None,
        });
        let (place, signs) = formulas.nth(index)?;
        let source = Source::new(&inner.text[place.clone()], inner.piece(), Some(signs));
        Some(Self {
            at,
            cell,
            place,
            signs: Some(signs),
            source,
        })
    }

    /// Its TeX.
    #[must_use]
    pub fn tex(&self) -> &str {
        &self.source.tex
    }

    /// The signs around it. `None` for a `math` block.
    #[must_use]
    pub fn signs(&self) -> Option<Signs> {
        self.signs
    }

    /// Where it is in the document, with its signs. For a `math` block it is the code between the fences.
    #[must_use]
    pub fn range(&self) -> ByteRange {
        ByteRange::new(self.outer(self.place.start), self.outer(self.place.end))
    }

    /// Whether Enter can put a line break in it. `first` are the signs it had when it was opened.
    #[must_use]
    pub fn has_lines(&self, first: Option<Signs>) -> bool {
        match self.signs {
            None => true,
            Some(_) => {
                first == Some(Signs::Dollars) && self.at.piece().kind == PieceKind::Paragraph
            }
        }
    }

    /// Where byte `at` of the TeX is in the document.
    #[must_use]
    pub fn place(&self, at: usize) -> u32 {
        self.outer(self.place.start + self.source.place(at))
    }

    /// The byte of the TeX that `caret` is at in the document, or the nearest one.
    #[must_use]
    pub fn at(&self, caret: u32) -> usize {
        let caret = self.cell.as_ref().map_or(caret, |cell| cell.inner(caret)) as usize;
        self.source.at(caret.saturating_sub(self.place.start))
    }

    /// What makes `tex` of the TeX, with the caret at byte `at` of it. `first` are the signs that the formula had when it
    /// was opened: they come back when they can. A `math` block has none.
    #[must_use]
    pub fn write(&self, first: Option<Signs>, tex: &str, at: usize) -> Written {
        let at = normalize(&tex[..at], LineEnding::Lf).len();
        let tex = normalize(tex, LineEnding::Lf);
        if tex == self.source.tex {
            let edited = Edited::moved(self.place(at) as usize);
            return Written::new(edited, tex);
        }
        if self.is_in_label() {
            return Written::Refused;
        }
        match first.or(self.signs) {
            Some(first) if self.signs.is_some() => self.write_signs(first, &tex, at),
            _ => self.write_code(&tex, at),
        }
    }

    /// As [`FormulaSpot::write`], for a formula that was deleted. It is in the text that `back` makes of `text`, and the edit
    /// is one of `text`. `Emptied` changes nothing: all of the TeX waits.
    #[must_use]
    pub fn write_again(
        &self,
        text: &str,
        back: &Replacement,
        first: Option<Signs>,
        tex: &str,
        at: usize,
    ) -> Written {
        match self.write(first, tex, at) {
            Written::Edited { edited, now, shown } => {
                let edited = as_one(text, back, self.at.text, &edited);
                edited.map_or(Written::Refused, |edited| Written::Edited {
                    edited,
                    now,
                    shown,
                })
            }
            Written::Emptied(_) => Written::Emptied(Edited::moved(back.range.start as usize)),
            Written::Refused => Written::Refused,
        }
    }

    /// Whether it is in a link whose text is its label too, as `[$x$]`. Another TeX would be another label.
    fn is_in_label(&self) -> bool {
        let at = self.inner();
        let inlines = inlines(at.text, at.piece(), &at.split.definitions);
        marks(at.text, &inlines).into_iter().any(|marks| {
            let is_label = matches!(&at.text[marks.close.clone()], "]" | "][]");
            marks.kind == MarkKind::Link && is_label && marks.hold(&self.place)
        })
    }

    fn write_signs(&self, first: Signs, tex: &str, at: usize) -> Written {
        let around = Around {
            at: self.inner(),
            place: self.place.clone(),
        };
        let old = &around.at.text[self.place.clone()];
        let ending = self.at.ending;
        let given = (tex, at);
        let tex = self.source.with(old, tex, at, ending, &around.prefix());
        let (edited, form) = match both::write(&around, first, tex, self.source.padded) {
            Ok(written) => written,
            Err(No::Tex) => return self.emptied(),
            Err(No::Signs) => return Written::Refused,
        };
        if form.source == old {
            let edited = Edited::moved(self.outer(self.place.start + form.caret) as usize);
            return Written::of(edited, &form, around.at, given);
        }
        let edited = match &self.cell {
            None => Some(edited),
            Some(cell) => cell.write(edited),
        };
        edited.map_or(Written::Refused, |edited| {
            Written::of(edited, &form, around.at, given)
        })
    }

    /// The deletion of the formula.
    fn emptied(&self) -> Written {
        let kept = Kept::default();
        let edited = match &self.cell {
            None => Some(delete(self.at, self.range(), &kept)),
            Some(cell) => cell.delete(self.range(), &kept),
        };
        edited.map_or(Written::Refused, Written::Emptied)
    }

    /// The edit of a `math` block, by the rules for code.
    fn write_code(&self, tex: &str, at: usize) -> Written {
        let Difference { old, new } = Difference::of(&self.source.tex, tex);
        let range = ByteRange::new(self.place(old.start), self.place(old.end));
        let kept = Kept::default();
        let edited = if new.is_empty() {
            Some(delete(self.at, range, &kept))
        } else {
            insert(self.at, range, &tex[new.clone()], &kept)
        };
        let Some(mut edited) = edited else {
            return Written::Refused;
        };
        if at != new.end {
            edited.caret = self.caret_from(&edited, tex, new.end, at);
        }
        Written::new(edited, tex.to_owned())
    }

    /// Where byte `to` of `tex` is after `edited`, whose caret is at byte `from` of it.
    fn caret_from(&self, edited: &Edited, tex: &str, from: usize, to: usize) -> u32 {
        let apart = |caret| edited.made.clone().apart_at(self.at.text, caret);
        let (made, caret) = apart(edited.caret);
        let Some(text) = made.apply(self.at.text) else {
            return edited.caret;
        };
        let lines = |range: Range<usize>| tex[range].matches('\n').count();
        let mut line = line_start(&text, caret as usize);
        if to < from {
            for _ in 0..lines(to..from) {
                line = line_start(&text, crate::pieces::trim_break(&text, line));
            }
        } else {
            for _ in 0..lines(from..to) {
                line = line_end(&text, line);
            }
        }
        let start = tex[..to].rfind('\n').map_or(0, |found| found + 1);
        let prefix = self.at.piece().line_prefix(&text, line);
        let place = (line + prefix + to - start) as u32;
        // Line breaks that the edit has to keep apart are put in only when it is made.
        let added = (made.text.len() - edited.made.text.len()) as u32;
        let mut before = (0..=added).map(|added| place.saturating_sub(added));
        before.find(|&at| apart(at).1 == place).unwrap_or(place)
    }

    /// The text that the formula is in: that of the cell, or the document.
    fn inner(&self) -> Spot<'_> {
        self.cell.as_ref().map_or(self.at, CellSpot::spot)
    }

    fn outer(&self, at: usize) -> u32 {
        let at = at as u32;
        self.cell.as_ref().map_or(at, |cell| cell.outer(at))
    }
}

/// `tex` with the spaces that `now`, as it is read, has at the start of its lines, and where byte `caret` is then. Behind a
/// quote mark or in an item, some of them are no part of the TeX. Kept, they would be written again with the next key.
/// Also gives how many of them the caret was before.
fn with_starts_of(tex: &str, caret: usize, now: &Source) -> Option<(String, usize, usize)> {
    let start = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let mut read = now.tex.split('\n').enumerate();
    let mut out = String::with_capacity(tex.len());
    let (mut at, mut moved, mut ahead) = (0, caret, 0);
    for (index, line) in tex.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        // Empty lines wait.
        let is_empty = start(line) == line.len();
        let read = if is_empty { None } else { read.next() };
        // Spaces right behind the sign wait too.
        let read = read.filter(|(line, _)| *line > 0 || !now.is_beside_sign());
        let gone = read.map_or(0, |(_, read)| start(line).saturating_sub(start(read)));
        if caret >= at {
            moved -= gone.min(caret - at);
            ahead = gone.saturating_sub(caret - at);
        }
        out.push_str(&line[gone..]);
        at += line.len() + 1;
    }
    (out.len() < tex.len()).then_some((out, moved, ahead))
}

fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}

#[cfg(test)]
mod tests;
