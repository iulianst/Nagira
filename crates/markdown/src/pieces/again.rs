//! Brings the pieces of a text up to date after an edit, by splitting only what is around it.

use std::ops::Range;

use nagira_core::{ByteRange, Replacement};

use super::{Front, Piece, PieceKind, Resplit, Split, split, split_from};

/// How many restarts after the edit the first window goes to. It ends before the last of them, so with
/// two it has one to stop at.
const FIRST_WINDOW: usize = 2;

/// How many times more restarts each next window has.
const WINDOW_GROWTH: usize = 4;

/// An edit, seen by what it moves.
#[derive(Clone, Copy)]
struct Moved {
    /// Where the edit starts, in both texts.
    start: u32,
    /// Where it ends in the text before it.
    end: u32,
    /// Where it ends in the text after it.
    new_end: u32,
}

impl Moved {
    fn of(made: &Replacement) -> Self {
        Self {
            start: made.range.start,
            end: made.range.end,
            new_end: made.range.start + made.text.len() as u32,
        }
    }

    /// Where a place at or after the edit is now.
    fn now(self, before: u32) -> u32 {
        before - self.end + self.new_end
    }

    /// Where a place that is now at or after the edit was.
    fn before(self, now: u32) -> u32 {
        now - self.new_end + self.end
    }
}

impl Piece {
    /// Moves its ranges to where `place` says each end is.
    fn place(&mut self, place: impl Fn(u32) -> u32) {
        for range in [&mut self.range, &mut self.content] {
            *range = ByteRange::new(place(range.start), place(range.end));
        }
    }
}

/// The part of a text that was split again.
struct Window {
    /// Where it starts, in both texts.
    start: u32,
    /// The restart it stops at, by its place in the text before the edit, or none for the end.
    stop: Option<u32>,
    /// The pieces before the edit that it takes the place of.
    old: Range<usize>,
    pieces: Vec<Piece>,
    restarts: Vec<u32>,
}

impl Split {
    /// Brings the pieces up to date with `text`, in which `made` has just been made.
    pub fn update(&mut self, text: &str, made: &Replacement) -> Resplit {
        let edit = Moved::of(made);
        if self.pieces.is_empty() || self.is_front_matter_edited(text, edit) {
            return self.replace_all(text, edit);
        }
        let mut window = self.window(text, edit);
        let changed = self.trim(&mut window, edit);
        let is_source = |piece: &Piece| piece.kind == PieceKind::Source;
        // The definitions of links are in source, and can be used anywhere.
        if self.pieces[changed.clone()].iter().any(is_source) || window.pieces.iter().any(is_source)
        {
            return self.replace_all(text, edit);
        }
        self.put(window, changed, edit)
    }

    /// Splits all of `text`.
    fn replace_all(&mut self, text: &str, edit: Moved) -> Resplit {
        let fresh = split(text);
        let mut window = Window {
            start: 0,
            stop: None,
            old: 0..self.pieces.len(),
            pieces: fresh.pieces.clone(),
            restarts: Vec::new(),
        };
        let removed = self.trim(&mut window, edit);
        let definitions_changed = fresh.definitions != self.definitions;
        *self = fresh;
        Resplit {
            removed,
            added: window.pieces.len(),
            definitions_changed,
        }
    }

    /// Whether the edit can change what is front matter, and with it everything below.
    fn is_front_matter_edited(&self, text: &str, edit: Moved) -> bool {
        match self.front {
            Front::Closed(end) => edit.start <= end,
            Front::Open => true,
            Front::None => edit.start < 3 && Front::of(text) != Front::None,
        }
    }

    /// Splits from a restart before the edit to the first one after it where nothing changed.
    fn window(&self, text: &str, edit: Moved) -> Window {
        // An edit can join a block to the one above, so the last restart before it is not enough.
        let before = self.restarts.partition_point(|&at| at <= edit.start);
        let start = self.restarts[before.saturating_sub(2)];
        let first = self
            .pieces
            .partition_point(|piece| piece.range.start < start);
        let after = &self.restarts[self.restarts.partition_point(|&at| at < edit.end)..];
        let mut count = FIRST_WINDOW;
        loop {
            let end = after
                .get(count - 1)
                .map_or(text.len(), |&at| edit.now(at) as usize);
            let front = if start == 0 { self.front } else { Front::None };
            let fresh = split_from(&text[start as usize..end], front);
            let whole = end == text.len();
            let restarts: Vec<u32> = fresh.restarts.iter().map(|at| at + start).collect();
            let stop = restarts.iter().copied().find(|&at| {
                at > start
                    && at >= edit.new_end
                    && self.restarts.binary_search(&edit.before(at)).is_ok()
            });
            if stop.is_none() && !whole {
                count *= WINDOW_GROWTH;
                continue;
            }
            let mut window = Window {
                start,
                stop: stop.map(|at| edit.before(at)),
                old: first..self.pieces.len(),
                pieces: fresh.pieces,
                restarts,
            };
            for piece in &mut window.pieces {
                piece.place(|at| at + start);
            }
            if let (Some(now), Some(before)) = (stop, window.stop) {
                window.pieces.retain(|piece| piece.range.start < now);
                window.restarts.retain(|&at| at < now);
                window.old.end = self
                    .pieces
                    .partition_point(|piece| piece.range.start < before);
            }
            return window;
        }
    }

    /// Takes the pieces off both ends of `window` that are the same as before, but for being moved.
    /// Returns which pieces are not.
    fn trim(&self, window: &mut Window, edit: Moved) -> Range<usize> {
        let old = &self.pieces[window.old.clone()];
        let first = old
            .iter()
            .zip(&window.pieces)
            .take_while(|(was, is)| was.range.end <= edit.start && was == is)
            .count();
        let last = old[first..]
            .iter()
            .rev()
            .zip(window.pieces[first..].iter().rev())
            .take_while(|(was, is)| {
                was.range.start >= edit.end && {
                    let mut was = (*was).clone();
                    was.place(|at| edit.now(at));
                    was == **is
                }
            })
            .count();
        window.pieces.truncate(window.pieces.len() - last);
        window.pieces.drain(..first);
        window.old.start + first..window.old.end - last
    }

    /// Puts `window`, trimmed, in the place of the pieces `changed`.
    fn put(&mut self, window: Window, changed: Range<usize>, edit: Moved) -> Resplit {
        let added = window.pieces.len();
        for piece in &mut self.pieces[changed.end..] {
            piece.place(|at| edit.now(at));
        }
        self.pieces.splice(changed.clone(), window.pieces);
        let from = self.restarts.partition_point(|&at| at < window.start);
        let to = window.stop.map_or(self.restarts.len(), |stop| {
            self.restarts.partition_point(|&at| at < stop)
        });
        for at in &mut self.restarts[to..] {
            *at = edit.now(*at);
        }
        self.restarts.splice(from..to, window.restarts);
        Resplit {
            removed: changed,
            added,
            definitions_changed: false,
        }
    }
}

#[cfg(test)]
mod tests;
