//! What the commands do on the page: to what is selected, to the word or block with the caret, or in the empty
//! row with it.

mod table;

use std::cell::RefCell;

use nagira_core::newline::LineEnding;
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{
    BlockType, CellSpot, Edited, Format, Formats, Kept, LinkParts, Shifted, State, block_state,
    block_type, can_continue, can_restart, continue_numbers, format_state, formats_at, has_word_at,
    link_at, restart_numbers, set_block, set_block_on_row, set_format, set_link,
};
use nagira_markdown::{PieceKind, Place};

use super::keys::Press;
use super::selected::Selected;
use super::{Page, Where};
use crate::commands::Command;
use crate::document::Document;

/// The states of the commands that were asked for, as long as nothing they depend on changes. To find one can take
/// all of a long selection, and the toolbar asks each time it is drawn.
#[derive(Clone, Debug, Default)]
pub(super) struct Known(RefCell<States>);

#[derive(Clone, Debug, Default)]
struct States {
    /// What they were found for.
    of: Option<Situation>,
    found: Vec<(Command, State)>,
}

impl States {
    /// The state of `command`, if it was found for `now`. Forgets what was found for anything else.
    fn state(&mut self, now: Situation, command: Command) -> Option<State> {
        if self.of != Some(now) {
            *self = Self {
                of: Some(now),
                found: Vec::new(),
            };
        }
        let mut found = self.found.iter();
        found
            .find(|(other, _)| *other == command)
            .map(|(_, state)| *state)
    }
}

/// What the state of a command depends on. Each edit counts the revision up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Situation {
    revision: u64,
    place: Where,
    /// How deep in quotes a row is that is not written.
    depth: Option<usize>,
    ends: Selected,
    formats: Option<Formats>,
}

impl Page {
    /// Whether what is selected has what `command` makes, and whether the command would change something.
    pub(crate) fn state_of(&self, text: &str, command: Command) -> State {
        let now = Situation {
            revision: self.revision,
            place: self.active.place,
            depth: self.row.as_ref().map(|row| row.depth),
            ends: self.ends(),
            formats: self.kept.formats,
        };
        if let Some(state) = self.known.0.borrow_mut().state(now, command) {
            return state;
        }
        // To find it can take a copy of the page, so what is known is not borrowed here.
        let state = self.find_state(text, command);
        self.known.0.borrow_mut().found.push((command, state));
        state
    }

    fn find_state(&self, text: &str, command: Command) -> State {
        if self.is_in_row() {
            return self.state_in_row(text, command);
        }
        if matches!(self.active.place, Where::Cell(_)) && self.selected.is_none() {
            return self.state_in_cell(text, command);
        }
        let range = self.chosen();
        match command {
            Command::Text(format) => {
                let state = format_state(text, &self.split, range, format);
                if state.can_apply && self.is_for_typing(text) {
                    let is_on = self.next_formats(text).has(format);
                    return State { is_on, ..state };
                }
                state
            }
            Command::Block(to) => block_state(text, &self.split, self.chosen_blocks(), to),
            Command::Link => {
                let link = link_at(text, &self.split, range);
                State {
                    is_on: link.as_ref().is_some_and(|link| link.is_link),
                    can_apply: link.is_some(),
                }
            }
            Command::Restart => greyed_unless(can_restart(text, &self.split, self.ends().caret)),
            Command::Continue => greyed_unless(can_continue(text, &self.split, self.ends().caret)),
            Command::Language => greyed_unless(self.language_place(text).is_some()),
            Command::InsertTable | Command::Table(_) | Command::DeleteTable => {
                greyed_unless(self.can_change_table(text, command))
            }
        }
    }

    /// The state in a cell, which holds text and no blocks.
    fn state_in_cell(&self, text: &str, command: Command) -> State {
        let range = self.chosen();
        let state = match command {
            Command::Text(format) => self.on_cell(text, LineEnding::Lf, |cell| {
                let state = cell.format_state(range, format);
                if state.can_apply && range.is_empty() && !cell.has_word_at(range.start) {
                    let is_on = cell.formats_at(range.start, &self.kept).has(format);
                    return State { is_on, ..state };
                }
                state
            }),
            Command::Link => self.link(text).map(|link| State {
                is_on: link.is_link,
                can_apply: true,
            }),
            _ => None,
        };
        state.unwrap_or_else(|| greyed_unless(self.can_change_table(text, command)))
    }

    /// The state in an empty row, where a command changes what is typed next.
    fn state_in_row(&self, text: &str, command: Command) -> State {
        let is_on = match command {
            Command::Text(format) => self.next_formats(text).has(format),
            Command::Block(BlockType::Paragraph) => true,
            Command::Block(BlockType::Quote) => self.quotes_of_row(text) > 0,
            _ => false,
        };
        let is_idle = matches!(
            command,
            Command::Block(BlockType::Paragraph)
                | Command::Restart
                | Command::Continue
                | Command::Language
                | Command::Table(_)
                | Command::DeleteTable
        );
        let can_apply = match command {
            Command::InsertTable => self.can_change_table(text, command),
            // In a row of a block that goes on, such as HTML, there is no other one.
            _ => !is_idle && !self.kept.is_in_block,
        };
        State { is_on, can_apply }
    }

    /// The type of the text in the block with the caret: a paragraph, a heading or code.
    pub(crate) fn type_of_block(&self, text: &str) -> Option<BlockType> {
        if self.is_in_row() {
            return Some(BlockType::Paragraph);
        }
        if matches!(self.active.place, Where::Cell(_)) {
            return None;
        }
        block_type(text, &self.split, self.ends().caret)
    }

    /// Does what `command` does without a form.
    pub(crate) fn change(&mut self, doc: &mut Document, command: Command) {
        let (text, ending) = (doc.text(), doc.ending());
        if !self.state_of(text, command).can_apply {
            return;
        }
        let shifted = match command {
            Command::Text(format) if self.is_for_typing(text) => {
                self.switch_next(text, ending, format);
                // What is typed next is a step of its own.
                doc.end_run();
                return;
            }
            Command::Text(format) if self.active_cell().is_some() => self
                .on_cell(text, ending, |cell| cell.set_format(self.chosen(), format))
                .flatten(),
            Command::Text(format) => set_format(text, &self.split, self.chosen(), format),
            // As Enter does, which leaves the quote too.
            Command::Block(BlockType::Quote)
                if self.is_in_row() && self.quotes_of_row(text) > 0 =>
            {
                self.press(doc, Press::Enter);
                return;
            }
            Command::Block(to) => self.with_block(text, ending, to),
            Command::Restart => {
                restart_numbers(text, ending, &self.split, self.ends().caret, self.chosen())
            }
            Command::Continue => {
                continue_numbers(text, ending, &self.split, self.ends().caret, self.chosen())
            }
            Command::InsertTable | Command::Table(_) | Command::DeleteTable => {
                self.change_table(doc, command);
                return;
            }
            Command::Link | Command::Language => None,
        };
        let Some(shifted) = shifted else {
            return;
        };
        if Command::AROUND.contains(&command) || Command::NUMBERING.contains(&command) {
            self.keep_tag(doc, |page, doc| page.take_change(doc, shifted));
        } else {
            self.take_change(doc, shifted);
        }
    }

    /// Makes a change and selects again what was selected. If no block comes or goes, the caret stays in its own,
    /// so that the page does not scroll.
    fn take_change(&mut self, doc: &mut Document, Shifted { edited, range }: Shifted) {
        let Selected { anchor, caret } = self.ends();
        let is_backward = caret < anchor;
        let count = self.split.pieces.len();
        // An edit in a cell leaves the caret there.
        let place = self.active.place;
        let is_in_cell = self.active_cell().is_some();
        self.make(doc, Some(edited));
        if range.is_empty() {
            return;
        }
        if !is_in_cell && self.split.pieces.len() == count {
            self.go_back_to(doc.text(), place);
        }
        let selected = Selected {
            anchor: if is_backward { range.end } else { range.start },
            caret: if is_backward { range.start } else { range.end },
        };
        self.select_whole(doc.text(), selected);
    }

    /// What is selected, in one block or over several, or the caret.
    fn chosen(&self) -> ByteRange {
        self.selected
            .map_or_else(|| self.selection(), Selected::range)
    }

    /// What the commands for blocks change: what is selected, or the code with the caret in its tag. The name selected
    /// there is not text of the block.
    fn chosen_blocks(&self) -> ByteRange {
        match self.active.place {
            Where::Language(_) if self.selected.is_none() => {
                ByteRange::new(self.caret(), self.caret())
            }
            _ => self.chosen(),
        }
    }

    /// Whether the caret is in an empty row and nothing is selected.
    fn is_in_row(&self) -> bool {
        let is_row = matches!(
            self.active.place,
            Where::Row | Where::End | Where::New(_) | Where::Below(_)
        );
        is_row && self.selected.is_none()
    }

    /// How deep in quotes the empty row with the caret is.
    fn quotes_of_row(&self, text: &str) -> usize {
        match self.active.place {
            Where::Below(piece) => self.split.pieces[piece].quotes(),
            _ => self.row_depth(text),
        }
    }

    /// Whether a command for text changes the text typed next: there is no text for it.
    fn is_for_typing(&self, text: &str) -> bool {
        let range = self.chosen();
        if self.active_cell().is_some() {
            let has_word = |cell: &CellSpot<'_>| cell.has_word_at(range.start);
            let has_word = self.on_cell(text, LineEnding::Lf, has_word);
            return range.is_empty() && has_word == Some(false);
        }
        self.is_in_row() || range.is_empty() && !has_word_at(text, &self.split, range.start)
    }

    /// The formats that text typed next gets.
    fn next_formats(&self, text: &str) -> Formats {
        if self.active_cell().is_some() {
            let formats = |cell: &CellSpot<'_>| cell.formats_at(self.caret(), &self.kept);
            let formats = self.on_cell(text, LineEnding::Lf, formats);
            return formats.unwrap_or_default();
        }
        let piece = self.active.place.piece().filter(|_| !self.is_in_row());
        piece.and_then(|piece| self.spot(text, piece)).map_or_else(
            || self.kept.formats.unwrap_or_default(),
            |at| formats_at(at, self.caret(), &self.kept),
        )
    }

    /// Switches a format of the text typed next.
    fn switch_next(&mut self, text: &str, ending: LineEnding, format: Format) {
        let formats = self.next_formats(text);
        let mut switched = formats.switched(format, text, &self.split, self.caret());
        // The caret of a row that is not written is beside other text.
        self.in_new_row(text, ending, |page, written, caret| {
            switched = formats.switched(format, written, &page.split, caret);
            None
        });
        self.kept.formats = Some(switched);
    }

    /// The edit that makes what is selected, or the block or row with the caret, a block of type `to`.
    fn with_block(&self, text: &str, ending: LineEnding, to: BlockType) -> Option<Shifted> {
        if !self.is_in_row() {
            return set_block(text, ending, &self.split, self.chosen_blocks(), to);
        }
        let edited = match self.active.place {
            Where::New(_) | Where::Below(_) => self.in_new_row(text, ending, |page, text, _| {
                page.with_block(text, ending, to)
                    .map(|shifted| shifted.edited)
            }),
            _ => set_block_on_row(text, ending, &self.split, self.caret(), to, &self.kept),
        };
        edited.map(at_caret)
    }

    /// What the form of the link starts with. `None` where no link can be.
    pub(crate) fn link(&self, text: &str) -> Option<LinkParts> {
        if self.is_in_row() {
            return Some(LinkParts {
                has_own_address: true,
                ..LinkParts::default()
            });
        }
        if self.active_cell().is_some() {
            let link = |cell: &CellSpot<'_>| cell.link_at(self.chosen());
            return self.on_cell(text, LineEnding::Lf, link).flatten();
        }
        link_at(text, &self.split, self.chosen())
    }

    /// Makes what is selected, or the word or link with the caret, a link with the text `label` to `address`.
    /// Returns whether Markdown has a form for that.
    pub(crate) fn set_link(&mut self, doc: &mut Document, label: &str, address: &str) -> bool {
        let link = self.with_link(doc.text(), doc.ending(), label, address);
        let is_made = link.is_some();
        if let Some(shifted) = link {
            self.take_change(doc, shifted);
        }
        is_made
    }

    fn with_link(
        &self,
        text: &str,
        ending: LineEnding,
        label: &str,
        address: &str,
    ) -> Option<Shifted> {
        match self.active.place {
            Where::New(_) | Where::Below(_) | Where::End if self.is_in_row() => {
                let edited = self.in_new_row(text, ending, |page, text, _| {
                    let link = page.with_link(text, ending, label, address)?;
                    Some(link.edited)
                });
                edited.map(at_caret)
            }
            Where::Cell(_) if self.selected.is_none() => self
                .on_cell(text, ending, |cell| {
                    cell.set_link(self.chosen(), label, address)
                })
                .flatten(),
            _ => set_link(text, ending, &self.split, self.chosen(), label, address),
        }
    }

    /// The language of the code with the caret, and what comes before it on its line. `None` for code without a
    /// line for it, and elsewhere.
    fn language_place(&self, text: &str) -> Option<ByteRange> {
        let piece = self.active.place.field_piece()?;
        let pieces = &self.split.pieces[..=piece];
        let first = pieces
            .iter()
            .rfind(|piece| matches!(piece.place, Place::Only | Place::First))?;
        let is_code = matches!(first.kind, PieceKind::Code(_));
        first.language(text).filter(|_| is_code)
    }

    /// The language of the code with the caret.
    pub(crate) fn language<'a>(&self, text: &'a str) -> Option<&'a str> {
        let range = self.language_place(text)?;
        Some(text[range.start as usize..range.end as usize].trim())
    }

    /// Names the language of the code with the caret. Returns whether the fence can have that name.
    pub(crate) fn set_language(&mut self, doc: &mut Document, name: &str) -> bool {
        let text = doc.text();
        let Some(place) = self.language_place(text) else {
            return false;
        };
        let old = &text[place.start as usize..place.end as usize];
        let start = place.start as usize + (old.len() - old.trim_start().len());
        let range = ByteRange::new(start as u32, (start + old.trim().len()) as u32);
        let fence = text[..place.start as usize].chars().next_back();
        let name = name.trim();
        // It would make the fence longer, or no fence at all.
        let is_fence = |mark: char| fence == Some(mark);
        let is_refused = name.contains(['\r', '\n'])
            || name.starts_with(is_fence)
            || fence == Some('`') && name.contains('`');
        if is_refused {
            return false;
        }
        let made = Replacement {
            range,
            text: name.to_owned(),
        };
        let caret = made.moved(self.caret());
        let edited = Edited {
            made,
            caret,
            kept: Kept::default(),
        };
        self.make(doc, Some(edited));
        true
    }
}

/// The state of a command that is never on.
const fn greyed_unless(can_apply: bool) -> State {
    State {
        is_on: false,
        can_apply,
    }
}

/// An edit that leaves nothing selected.
fn at_caret(edited: Edited) -> Shifted {
    let range = ByteRange::new(edited.caret, edited.caret);
    Shifted { edited, range }
}

#[cfg(test)]
pub(super) mod tests;
