//! Typed text. It is no Markdown yet, so that each `\` in it has to be seen: in text it is written twice, as it would
//! escape a sign behind it. Code and TeX have no escapes, so there it is written once. A sign can make code or a formula of
//! what was typed before it, or text of that again, and then the backslashes typed there follow.

use std::ops::Range;

use nagira_core::newline::is_break;
use nagira_core::{ByteRange, Replacement};

use super::backslash::{Seen, Words, after, ends_in_bare, in_words, is_in_literal, seen};
use super::paragraph::Paragraph;
use super::shown::MarkKind;
use super::{Edited, Split};
use crate::inline::literals;

/// How many typed backslashes are remembered. The oldest go first.
const MOST: usize = 64;

/// The backslashes typed in the paragraph, heading or cell with the caret, so that none that was in the file is changed.
/// Only text typed, pasted or deleted there moves them. All else forgets them, and then they stay as they are.
///
/// **Invariant:** a backslash of the file is never one of these. An edit adds only what is in text typed right then, and nothing
/// where that took the place of a backslash that is not one of these: an input method can write a word of the file again.
/// What an edit pastes or deletes adds none.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Backslashes(Vec<Backslash>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Backslash {
    /// Where it is in the document.
    at: usize,
    /// Whether it is written twice.
    is_double: bool,
}

impl Backslash {
    fn end(self) -> usize {
        self.at + if self.is_double { 2 } else { 1 }
    }
}

impl Backslashes {
    /// Moves the places with an edit that was made right there. What it changed is forgotten.
    fn update(&mut self, made: &Replacement) {
        let (start, end) = (made.range.start as usize, made.range.end as usize);
        self.0.retain_mut(|one| {
            if one.end() <= start {
                return true;
            }
            let is_below = end <= one.at;
            if is_below {
                one.at = one.at - (end - start) + made.text.len();
            }
            is_below
        });
    }

    /// Those after `edited`, which put pasted text, `new`, in place of `range` of `text`. `split` has the pieces before that.
    #[must_use]
    pub fn after_paste(
        &self,
        text: &str,
        split: &Split,
        edited: &Edited,
        range: ByteRange,
        new: &str,
    ) -> Self {
        let mut after = self.clone();
        let made = exact(text, edited, range, new).filter(|_| !after.0.is_empty());
        let Some(made) = made else {
            return Self::default();
        };
        after.update(&made);
        let caret = edited.caret as usize;
        let kept = in_words(text, split, edited, caret, |words| after.keep_in(words));
        kept.map_or_else(Self::default, |()| after)
    }

    /// Forgets those that are not in `words`.
    fn keep_in(&mut self, words: &Words<'_>) {
        self.0.retain(|one| {
            let start = words.inner(one.at);
            let own = start.and_then(|start| {
                let end = start + one.end() - one.at;
                words.paragraph.source.get(start..end)
            });
            own.is_some_and(|own| own.bytes().all(|byte| byte == b'\\'))
        });
    }

    /// Whether all backslashes in `range` of `text` are among these.
    fn has_all(&self, text: &str, range: ByteRange) -> bool {
        let (start, end) = (range.start as usize, range.end as usize);
        let mut signs = text[start..end].match_indices('\\');
        let is_known = |at: usize| self.0.iter().any(|one| one.at <= at && at < one.end());
        signs.all(|(at, _)| is_known(start + at))
    }

    /// Whether all but those in `known` are in `place` of the document, where `new` was typed, and are no more than it has.
    fn adds_only(&self, known: &Self, place: Range<usize>, new: &str) -> bool {
        let mut added = self.0.iter().filter(|one| !known.0.contains(one));
        let count = added.clone().count();
        count <= new.matches('\\').count()
            && added.all(|one| place.start <= one.at && one.end() <= place.end)
    }

    /// Adds those of `written`, which ends at byte `end` of the document.
    fn add(&mut self, written: &str, end: usize, is_double: bool) {
        let mut at = end - written.len();
        while at < end {
            let one = Backslash { at, is_double };
            let is_one = written.as_bytes()[at + written.len() - end] == b'\\';
            if is_one {
                self.0.push(one);
            }
            at = if is_one { one.end() } else { at + 1 };
        }
        self.0.drain(..self.0.len().saturating_sub(MOST));
    }
}

/// Puts typed text in place of `range` of the document with `insert`, which takes Markdown. Without text it is a deletion. `split` has the
/// pieces of `text`, the document before the edit, and `typed` the backslashes that were typed in it. Those after the edit
/// are in [`super::Kept::backslashes`], which is empty if it is not sure where they went.
#[must_use]
pub fn insert_typed(
    text: &str,
    split: &Split,
    range: ByteRange,
    new: &str,
    typed: &Backslashes,
    insert: impl Fn(&str) -> Option<Edited>,
) -> Option<Edited> {
    if !new.contains('\\') && typed.0.is_empty() {
        return insert(new);
    }
    let doubled = new.replace('\\', "\\\\");
    let edited = insert(&doubled)?;
    let is_text = |words: &Words<'_>| seen(words) == Seen::Escaped && !is_in_literal(words);
    let is_double = doubled != new && at_last(text, split, &edited, is_text) == Some(true);
    let (written, edited) = if is_double || doubled == new {
        (doubled.as_str(), edited)
    } else {
        (new, insert(new)?)
    };
    // Before a sign, `insert` writes the last one twice where the others are single.
    let last_double = Some([written, "\\"].concat()).filter(|last_double| {
        let is_same = |double: Edited| double.made == edited.made && double.caret == edited.caret;
        ends_in_bare(written) && insert(last_double).is_some_and(is_same)
    });
    let all = last_double.as_deref().unwrap_or(written);
    let made = exact(text, &edited, range, all).or_else(|| {
        // A cell writes a `|` like this.
        let in_cell = (!all.contains('\\')).then(|| all.replace('|', "\\|"));
        exact(text, &edited, range, &in_cell?)
    });
    let Some(made) = made else {
        return Some(edited);
    };
    let can_add = typed.has_all(text, range);
    let mut known = typed.clone();
    known.update(&made);
    let mut typed = known.clone();
    let end = edited.caret as usize;
    if last_double.is_some() {
        typed.add(&written[..written.len() - 1], end - 2, false);
        typed.add("\\\\", end, true);
    } else {
        typed.add(written, end, is_double);
    }
    if !can_add {
        typed.clone_from(&known);
    }
    debug_assert!(typed.adds_only(&known, range.start as usize..end, new));
    let mut edited = follow(text, split, edited, &mut typed);
    edited.kept.backslashes = typed;
    Some(edited)
}

/// The change of `edited`, if it says where each `\` went: it only put `new` in place of `range` of `text`, or no `\` is in what
/// it changed, as where the marks of a format moved. `None` for all else.
fn exact(text: &str, edited: &Edited, range: ByteRange, new: &str) -> Option<Replacement> {
    let caret = range.start as usize + new.len();
    if edited.caret as usize == caret {
        let made = edited.made.apply(text)?;
        // A cell that ends with a `\` gets a space before its `|`.
        for space in ["", " "] {
            let asked = Replacement {
                range,
                text: [new, space].concat(),
            };
            if asked.apply(text)? == made {
                return Some(asked);
            }
        }
    }
    let old = |range: ByteRange| text.get(range.start as usize..range.end as usize);
    let changed = [old(range)?, new, old(edited.made.range)?, &edited.made.text];
    let has_none = changed.iter().all(|part| !part.contains('\\'));
    has_none.then(|| edited.made.clone())
}

/// What `then` gives right behind the last `\` before the caret.
fn at_last<T>(
    text: &str,
    split: &Split,
    edited: &Edited,
    then: impl FnOnce(&Words<'_>) -> T,
) -> Option<T> {
    let made = edited.made.apply(text)?;
    let at = made.get(..edited.caret as usize)?.rfind('\\')? + 1;
    in_words(text, split, edited, at, then)
}

/// `edited`, with the backslashes typed in the text with the caret as they have to be there: once in code and formulas, and
/// twice elsewhere.
fn follow(text: &str, split: &Split, edited: Edited, typed: &mut Backslashes) -> Edited {
    let caret = edited.caret as usize;
    let wrong = |words: &Words<'_>| {
        typed.keep_in(words);
        Followed::new(words, typed).changes(words)
    };
    let Some(wrong) = in_words(text, split, &edited, caret, wrong) else {
        *typed = Backslashes::default();
        return edited;
    };
    let (Some(first), Some(last)) = (wrong.first(), wrong.last()) else {
        return edited;
    };
    let range = first.at..last.end();
    let made = edited.made.apply(text);
    let own = made.as_ref().and_then(|made| made.get(range.clone()));
    let Some(mut new) = own.map(str::to_owned) else {
        return edited;
    };
    for one in wrong.iter().rev() {
        let own = one.at - range.start..one.end() - range.start;
        new.replace_range(own, if one.is_double { "\\" } else { "\\\\" });
    }
    let moved = |at: usize| {
        let above = wrong.iter().take_while(|one| one.at < at);
        above.fold(at, |at, one| if one.is_double { at - 1 } else { at + 1 })
    };
    let Some(followed) = after(text, &edited, range, &new, moved(caret)) else {
        return edited;
    };
    for one in &mut typed.0 {
        let is_wrong = wrong.contains(one);
        *one = Backslash {
            at: moved(one.at),
            is_double: one.is_double != is_wrong,
        };
    }
    followed
}

/// What a backslash is in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Place {
    /// Text, where it is written twice.
    Text,
    /// Code, a formula or the like, by its number.
    Whole(usize),
}

/// A paragraph, heading or cell, and the backslashes typed in it.
#[derive(Clone)]
struct Followed {
    source: String,
    /// The places are in `source`, in order.
    own: Vec<Backslash>,
    caret: usize,
}

impl Followed {
    fn new(words: &Words<'_>, typed: &Backslashes) -> Self {
        let own = typed.0.iter().filter_map(|&one| {
            let at = words.inner(one.at)?;
            Some(Backslash { at, ..one })
        });
        let mut own: Vec<_> = own.collect();
        own.sort_unstable_by_key(|one| one.at);
        Self {
            source: words.paragraph.source.to_owned(),
            own,
            caret: words.at,
        }
    }

    /// The backslashes to write in the other way, as they are now, with their places in the document.
    fn changes(&self, words: &Words<'_>) -> Vec<Backslash> {
        if self.own.is_empty() {
            return Vec::new();
        }
        let mut now = self.clone();
        let mut places = now.places(&words.paragraph);
        // Those in one place go together. Where it would not stay what it is, it is left alone. So it is
        // where the caret would be behind a `\` that hides, until something else is typed.
        let mut left = Vec::new();
        while let Some(group) = now.wrong(&places, &left) {
            let next = now.turned(&places, group);
            let next_places = next.places(&words.paragraph);
            // Written twice, one before a `$` can make a formula. Once it would hide itself and the `$`.
            let stay = |(a, b): (&Place, &Place)| match (*a == Place::Text, *b == Place::Text) {
                (true, false) => group == Place::Text,
                (false, true) => false,
                _ => true,
            };
            let is_seen = group == Place::Text || !next.hides_before_caret();
            if is_seen && places.iter().zip(&next_places).all(stay) {
                (now, places) = (next, next_places);
                left.clear();
            } else {
                left.push(group);
            }
        }
        let pairs = self.own.iter().zip(&now.own);
        let changed = pairs.filter(|(was, is)| was.is_double != is.is_double);
        changed
            .map(|(was, _)| Backslash {
                at: words.outer(was.at),
                ..*was
            })
            .collect()
    }

    /// What each backslash is in.
    fn places(&self, paragraph: &Paragraph<'_>) -> Vec<Place> {
        let piece = paragraph.piece_in(&self.source);
        let paragraph = Paragraph::from_source(&self.source, piece, paragraph.definitions);
        let wholes = wholes(&paragraph);
        let holds = |one: &Backslash| {
            let mut wholes = wholes.iter();
            let place = wholes.position(|whole| whole.start < one.at && one.end() < whole.end);
            place.map_or(Place::Text, Place::Whole)
        };
        self.own.iter().map(holds).collect()
    }

    /// Whether the caret is behind a `\` that escapes what comes after it.
    fn hides_before_caret(&self) -> bool {
        let (above, below) = self.source.split_at(self.caret);
        let is_sign = |c: char| c.is_ascii_punctuation() || is_break(c);
        below.starts_with(is_sign) && ends_in_bare(above)
    }

    /// The first place that has backslashes written in the wrong way, but for those in `left`.
    fn wrong(&self, places: &[Place], left: &[Place]) -> Option<Place> {
        let mut pairs = self.own.iter().zip(places);
        let wrong = pairs.find(|(one, place)| {
            one.is_double != (**place == Place::Text) && !left.contains(place)
        });
        wrong.map(|(_, place)| *place)
    }

    /// The text with the backslashes in `group` written in the right way.
    fn turned(&self, places: &[Place], group: Place) -> Self {
        let mut next = Self {
            source: String::new(),
            own: Vec::new(),
            caret: self.caret,
        };
        let mut from = 0;
        for (one, place) in self.own.iter().zip(places) {
            next.source.push_str(&self.source[from..one.at]);
            let is_double = if *place == group {
                group == Place::Text
            } else {
                one.is_double
            };
            let new = Backslash {
                at: next.source.len(),
                is_double,
            };
            next.source.push_str(if is_double { "\\\\" } else { "\\" });
            from = one.end();
            if from <= self.caret {
                next.caret = next.source.len();
            }
            next.own.push(new);
        }
        let last = self.own.iter().rfind(|one| one.end() <= self.caret);
        next.caret += last.map_or(0, |one| self.caret - one.end());
        next.source.push_str(&self.source[from..]);
        next
    }
}

/// What has no escapes in `paragraph`, with its signs: formulas, inline code, HTML and web addresses.
fn wholes(paragraph: &Paragraph<'_>) -> Vec<Range<usize>> {
    let source = paragraph.source;
    let mut wholes = literals(source, &paragraph.piece, paragraph.definitions);
    let marks = paragraph.reading.marks.iter().filter(|marks| {
        let is_address = marks.kind == MarkKind::Link && source[marks.open.clone()] == *"<";
        marks.kind == MarkKind::Code || is_address
    });
    wholes.extend(marks.map(|marks| marks.open.start..marks.close.end));
    wholes.extend(paragraph.reading.html.iter().cloned());
    wholes
}

#[cfg(test)]
mod tests;
