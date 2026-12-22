//! One block's field. The field holds a copy of the block's source in which a line break inside a
//! paragraph is a space, so a wrapped paragraph flows as one. The copy has the length of the source,
//! so offsets are the same in both. An edit of the copy is turned into one replacement in the source.

use std::ops::Range;

use live_preview_spike::{Overlay, decorate};
use rune::TextEdit;
use rune_markdown::{Event, Options, Parser};

/// No caret in the block, so all its syntax is hidden.
const NO_CARET: Range<usize> = usize::MAX..usize::MAX;

/// A line break shown as a space, with the bytes that belong to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    /// The line break and the quote markers or indent after it.
    pub range: Range<usize>,
    /// The one byte of it that is shown, as a space.
    pub shown: usize,
}

/// The text a field shows for a source.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub text: String,
    pub joints: Vec<Joint>,
    pub hidden: Vec<Range<usize>>,
}

/// Copies `source` for a field. The copy has the same length and the same character boundaries.
#[must_use]
pub fn copy(source: &str) -> Copied {
    let mut bytes = source.as_bytes().to_vec();
    let mut hidden = Vec::new();
    for at in 0..bytes.len() {
        if bytes[at] == b'\r' {
            if bytes.get(at + 1) == Some(&b'\n') {
                hidden.push(at..at + 1);
            } else {
                bytes[at] = b'\n';
            }
        }
    }
    let mut joints = Vec::new();
    let mut open: Option<usize> = None;
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
        if let Some(start) = open.take() {
            let shown = shown_byte(source, start);
            joints.push(Joint {
                range: start..range.start.max(shown + 1),
                shown,
            });
        }
        if event == Event::SoftBreak {
            open = Some(range.start);
        }
    }
    for joint in &joints {
        bytes[joint.shown] = b' ';
        if joint.shown + 1 < joint.range.end {
            hidden.push(joint.shown + 1..joint.range.end);
        }
    }
    Copied {
        // Only ASCII bytes were replaced, by ASCII bytes.
        text: String::from_utf8(bytes).unwrap_or_else(|_| source.to_owned()),
        joints,
        hidden,
    }
}

/// The byte of the line break at `start` that the field shows: the `\n` of a CRLF.
fn shown_byte(source: &str, start: usize) -> usize {
    start + usize::from(source[start..].starts_with("\r\n"))
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// A block's source, with the field that shows it.
#[derive(Clone)]
pub struct Wrapped {
    source: String,
    /// Where the blank lines at the end start. The field leaves them out.
    body_end: usize,
    pub edit: TextEdit,
    pub overlay: Overlay,
}

impl Wrapped {
    #[must_use]
    pub fn new(source: &str) -> Self {
        let body_end = body_end(source);
        let mut edit = TextEdit::new(copy(&source[..body_end]).text).rich();
        edit.set_caret(0);
        let mut block = Self {
            source: source.to_owned(),
            body_end,
            edit,
            overlay: Overlay::default(),
        };
        block.refresh(false);
        block
    }

    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    #[must_use]
    pub fn body(&self) -> &str {
        &self.source[..self.body_end]
    }

    /// Replaces a range of the source from code, as a command would. The caret and an open
    /// composition stay with the text around them.
    pub fn replace(&mut self, range: Range<usize>, text: &str, active: bool) {
        self.source.replace_range(range, text);
        self.body_end = body_end(&self.source);
        self.refresh(active);
    }

    /// Takes the edit just made in the field into the source. Returns it as a replacement.
    pub fn sync(&mut self) -> Option<(Range<usize>, String)> {
        let copied = copy(self.body());
        let (range, text) = edit_between(&copied.text, &self.edit.text, self.edit.range().1)?;
        let range = whole_breaks(range, &copied.joints);
        self.source.replace_range(range.clone(), &text);
        self.body_end = self.body_end - range.len() + text.len();
        self.refresh(true);
        Some((range, text))
    }

    /// Derives the field's copy and overlay from the source. With `active`, the syntax at the
    /// caret is shown.
    pub fn refresh(&mut self, active: bool) {
        let copied = copy(self.body());
        if copied.text != self.edit.text {
            self.edit.amend_text(copied.text.clone());
        }
        let reveal = if active {
            let (start, end) = self.edit.range();
            start..end
        } else {
            NO_CARET
        };
        // Parsed with the document's line breaks. Only a lone `\r` differs, and it means the same.
        let lines = self.body_with_feeds();
        let mut overlay = decorate(&lines, reveal);
        overlay.concealed.extend(copied.hidden);
        let starts = std::iter::once(0).chain(lines.match_indices('\n').map(|(at, _)| at + 1));
        // The field has one block style per line it shows, so a joined line has none of its own.
        overlay.blocks = overlay
            .blocks
            .iter()
            .zip(starts)
            .filter(|(_, start)| !copied.joints.iter().any(|j| j.shown + 1 == *start))
            .map(|(block, _)| *block)
            .collect();
        self.edit.set_concealed(overlay.concealed.iter().cloned());
        self.edit.set_marks(overlay.marks.clone());
        self.edit.set_blocks(overlay.blocks.clone());
        self.overlay = overlay;
    }

    fn body_with_feeds(&self) -> String {
        let body = self.body();
        let mut out = String::with_capacity(body.len());
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            out.push(if c == '\r' && chars.peek() != Some(&'\n') {
                '\n'
            } else {
                c
            });
        }
        out
    }
}

/// Where the text of `source` ends: before the last line break that only blank lines follow.
fn body_end(source: &str) -> usize {
    let text = source.trim_end().len();
    source[text..]
        .find(['\r', '\n'])
        .map_or(source.len(), |at| text + at)
}

/// The one replacement that turns `old` into `new`, given the caret after it. A plain comparison
/// cannot tell which of two equal characters was typed or deleted; the caret can.
fn edit_between(old: &str, new: &str, caret: usize) -> Option<(Range<usize>, String)> {
    if old == new {
        return None;
    }
    let tail = new.len() - caret;
    let caret_fits =
        tail <= old.len() && old.as_bytes()[old.len() - tail..] == new.as_bytes()[caret..];
    let (old_limit, new_limit) = if caret_fits {
        (old.len() - tail, caret)
    } else {
        let same = old
            .bytes()
            .rev()
            .zip(new.bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let same = (0..=same)
            .rev()
            .find(|n| new.is_char_boundary(new.len() - n))
            .unwrap_or(0);
        (old.len() - same, new.len() - same)
    };
    let same = old.as_bytes()[..old_limit]
        .iter()
        .zip(&new.as_bytes()[..new_limit])
        .take_while(|(a, b)| a == b)
        .count();
    let start = (0..=same)
        .rev()
        .find(|&at| old.is_char_boundary(at) && new.is_char_boundary(at))
        .unwrap_or(0);
    Some((start..old_limit, new[start..new_limit].to_owned()))
}

/// Keeps an edit from cutting a shown line break apart: deleting any of it deletes all of it, and
/// text typed next to it goes before or after all of it.
fn whole_breaks(range: Range<usize>, joints: &[Joint]) -> Range<usize> {
    let Range { mut start, mut end } = range;
    for joint in joints {
        if start == end {
            if joint.range.start < start && start < joint.range.end {
                let at = if start <= joint.shown {
                    joint.range.start
                } else {
                    joint.range.end
                };
                (start, end) = (at, at);
            }
        } else if start < joint.range.end && joint.range.start < end {
            start = start.min(joint.range.start);
            end = end.max(joint.range.end);
        }
    }
    start..end
}
