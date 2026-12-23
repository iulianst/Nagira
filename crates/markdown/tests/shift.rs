//! Tab and Shift+Tab over the items that are selected.

mod common;

use std::mem::{Discriminant, discriminant};

use common::{files, nested, nested_with};
use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::edit::{
    Edited, Shifted, Spot, indent_between, indent_item, read, unindent_between, unindent_item,
};
use nagira_markdown::{Level, Piece, PieceKind, Split, split};
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
enum Key {
    Tab,
    Untab,
}
use Key::{Tab, Untab};

impl Key {
    fn over(self, text: &str, split: &Split, range: ByteRange) -> Option<Shifted> {
        match self {
            Tab => indent_between(text, dominant(text), split, range),
            Untab => unindent_between(text, dominant(text), split, range),
        }
    }

    fn on_one(self, at: Spot<'_>, caret: u32) -> Option<Edited> {
        match self {
            Tab => indent_item(at, caret),
            Untab => unindent_item(at, caret),
        }
    }
}

/// `marked` without the `«` and `»` around what is selected, and where that is.
fn selected(marked: &str) -> (String, ByteRange) {
    let start = marked.find('«').expect("a start");
    let text = marked.replacen('«', "", 1);
    let end = text.find('»').expect("an end");
    (
        text.replacen('»', "", 1),
        ByteRange::new(start as u32, end as u32),
    )
}

fn marked(text: &str, range: ByteRange) -> String {
    let (start, end) = (range.start as usize, range.end as usize);
    [&text[..start], "«", &text[start..end], "»", &text[end..]].concat()
}

/// What the key makes of the text with the selection between `«` and `»`, if anything.
fn pressed(key: Key, before: &str) -> Option<String> {
    let (text, range) = selected(before);
    let shifted = key.over(&text, &split(&text), range)?;
    assert_eq!(shifted.edited.caret, shifted.range.end, "{before:?}");
    let after = shifted.edited.made.apply(&text).expect("the range fits");
    Some(marked(&after, shifted.range))
}

/// Checks the key in each line ending.
fn presses(key: Key, before: &str, expected: &str) {
    for ending in ["\n", "\r\n", "\r"] {
        let [before, expected] = [before, expected].map(|text| text.replace('\n', ending));
        assert_eq!(
            pressed(key, &before).as_deref(),
            Some(expected.as_str()),
            "{key:?} {before:?}"
        );
    }
}

fn does_nothing(key: Key, before: &str) {
    for ending in ["\n", "\r\n", "\r"] {
        let before = before.replace('\n', ending);
        assert_eq!(pressed(key, &before), None, "{key:?} {before:?}");
    }
}

#[test]
fn selected_items_stay_next_to_each_other() {
    for (before, after) in [
        ("- x\n- «a\n- b»\n- c\n", "- x\n  - «a\n  - b»\n- c\n"),
        ("- x\n- a«a\n- b»b\n", "- x\n  - a«a\n  - b»b\n"),
        ("> - x\n> - «a\n> - b»\n", "> - x\n>   - «a\n>   - b»\n"),
        ("- x\n\n- «a\n\n- b»\n", "- x\n\n  - «a\n\n  - b»\n"),
        ("- x\n- [ ] «a\n- [x] b»\n", "- x\n  - [ ] «a\n  - [x] b»\n"),
        ("- x\n- «\n- b»\n", "- x\n\n  - «\n  - b»\n"),
        ("- x\n- «a\n- »\n", "- x\n  - «a\n  - »\n"),
    ] {
        presses(Tab, before, after);
        if !before.contains("- «\n") {
            presses(Untab, after, before);
        }
    }
    presses(Tab, "- x\n-  «a\n- b»\n", "- x\n  -  «a\n  - b»\n");
    // What is below the last of them goes with it, as it does for one item.
    presses(
        Untab,
        "- x\n  - «a\n  - b»\n  - c\n",
        "- x\n- «a\n- b»\n  - c\n",
    );
}

#[test]
fn a_nested_item_goes_with_the_one_around_it() {
    presses(
        Tab,
        "- x\n- «a\n  - a1\n- b»\n",
        "- x\n  - «a\n    - a1\n  - b»\n",
    );
    presses(Untab, "- x\n  - «a\n    - a1»\n", "- x\n- «a\n  - a1»\n");
    // The item around it can also be selected only below it.
    presses(
        Tab,
        "- w\n- x\n  - «a\n\n  p»\n",
        "- w\n  - x\n    - «a\n\n    p»\n",
    );
    presses(Tab, "- w\n- - «a\n\n  p»\n", "- w\n  - - «a\n\n    p»\n");
    does_nothing(Untab, "- «x\n  - a»\n");
}

#[test]
fn items_stay_when_the_first_of_them_cannot_move() {
    does_nothing(Tab, "- «a\n- b»\n");
    does_nothing(Tab, "- «a\n  - a1\n- b»\n- c\n");
    does_nothing(Tab, "- x\n\n1. «a\n2. b»\n");
    does_nothing(Tab, "- x\n* «a\n* b»\n");
    does_nothing(Untab, "- x\n- «a\n- b»\n");
    does_nothing(Untab, "> - «a\n> - b»\n");
    // Another list moves on its own.
    presses(Tab, "- x\n  - «a\n- b»\n", "- x\n  - «a\n  - b»\n");
    presses(Untab, "- x\n  - «a\n- b»\n", "- x\n- «a\n- b»\n");
}

#[test]
fn numbers_go_on_from_the_list_that_the_items_come_to() {
    for (key, before, after) in [
        (
            Tab,
            "1. x\n2. «a\n3. b»\n4. c\n",
            "1. x\n   1. «a\n   2. b»\n4. c\n",
        ),
        (
            Tab,
            "1. x\n   1. y\n2. «a\n3. b»\n",
            "1. x\n   1. y\n   2. «a\n   3. b»\n",
        ),
        (
            Tab,
            "1. x\n   1. y\n   1. z\n2. «a\n3. b»\n",
            "1. x\n   1. y\n   1. z\n   1. «a\n   1. b»\n",
        ),
        (
            Tab,
            "1. x\n   1. y\n   2. «a\n2. b»\n",
            "1. x\n   1. y\n      1. «a\n   2. b»\n",
        ),
        (
            Untab,
            "1. x\n   1. «a\n   2. b»\n2. y\n",
            "1. x\n2. «a\n3. b»\n2. y\n",
        ),
        (
            Untab,
            "8. x\n   - «a\n   - b\n   - c»\n   - d\n",
            "8. x\n9. «a\n10. b\n11. c»\n    - d\n",
        ),
        // Two lists in one item, moved one after the other.
        (
            Untab,
            "1. x\n   - «a\n   * b»\n   * c\n",
            "1. x\n2. «a\n3. b»\n   * c\n",
        ),
    ] {
        presses(key, before, after);
    }
}

#[test]
fn only_items_move() {
    presses(
        Tab,
        "- x\n- «a\n\n# h\n\np\n\n    code\n\n- q\n- r»\n",
        "- x\n  - «a\n\n# h\n\np\n\n    code\n\n- q\n- r»\n",
    );
    presses(
        Untab,
        "- x\n  - «a\n\np\n\n- q\n  - r»\n",
        "- x\n- «a\n\np\n\n- q\n  - r»\n",
    );
    does_nothing(Tab, "«p\n\n# h»\n");
    // Text of the item around them selects that one, which has nowhere to go.
    does_nothing(Untab, "1. x\n   - «a\n\n   p\n\n   - b»\n");
    // An item that has only a quote is one of the items next to it.
    presses(
        Tab,
        "- x\n- «a\n- > q\n- b»\n",
        "- x\n  - «a\n  - > q\n  - b»\n",
    );
}

#[test]
fn an_item_without_a_selected_letter_stays() {
    presses(Tab, "- x\n- a«\n- b»\n", "- x\n- a«\n  - b»\n");
    presses(Tab, "- x\n- «a\n- »b\n", "- x\n  - «a\n- »b\n");
    does_nothing(Tab, "- x\n- a«»\n");
}

#[test]
fn the_blank_line_above_an_empty_item_is_known() {
    let text = "- x\n-\n- b\n";
    let range = ByteRange::new(5, text.len() as u32 - 1);
    let shifted = Tab.over(text, &split(text), range).expect("they move");
    let after = shifted.edited.made.apply(text);
    assert_eq!(after.as_deref(), Some("- x\n\n  - \n  - b\n"));
    assert_eq!(shifted.edited.kept.blank, Some(ByteRange::new(4, 5)));
}

/// The bullet list with an item `w0`, `w1` and so on at each of `depths`, and where each word starts.
fn list(depths: &[usize]) -> (String, Vec<usize>) {
    let mut text = String::new();
    let mut words = Vec::new();
    for (index, depth) in depths.iter().enumerate() {
        text.push_str(&"  ".repeat(*depth));
        text.push_str("- ");
        words.push(text.len());
        text.extend(["w", &index.to_string(), "\n"]);
    }
    (text, words)
}

/// The item after the ones nested in the one at `item`.
fn below(depths: &[usize], item: usize) -> usize {
    let rest = depths[item + 1..].iter();
    item + 1 + rest.take_while(|depth| **depth > depths[item]).count()
}

/// The depths after the key with the items from one to another selected, and whether all of them moved.
fn moved(key: Key, depths: &[usize], from: usize, to: usize) -> (Vec<usize>, bool) {
    let mut out = depths.to_vec();
    let mut has_all = true;
    let mut can_move = false;
    let mut before = None;
    let mut item = from;
    while item <= to {
        let depth = depths[item];
        if before != Some(depth) {
            let above = depths[..item].iter().rev().find(|above| **above <= depth);
            can_move = match key {
                Tab => above == Some(&depth),
                Untab => depth > 0,
            };
        }
        before = Some(depth);
        has_all &= can_move;
        let end = below(depths, item);
        for depth in out[item..end].iter_mut().filter(|_| can_move) {
            match key {
                Tab => *depth += 1,
                Untab => *depth -= 1,
            }
        }
        item = end;
    }
    (out, has_all)
}

/// What a piece shows, with its kind.
fn look(text: &str, split: &Split, piece: &Piece) -> (Discriminant<PieceKind>, String) {
    let mut shown = match piece.kind {
        PieceKind::Paragraph | PieceKind::Heading(_) => {
            let reading = read(text, piece, &split.definitions);
            let shown = reading.shown.iter();
            shown.map(|shown| shown.text.as_ref()).collect()
        }
        _ => piece.unprefixed(text),
    };
    shown.retain(|char| !char.is_whitespace());
    (discriminant(&piece.kind), shown)
}

fn letters(text: &str) -> usize {
    text.chars().filter(|char| char.is_alphabetic()).count()
}

/// Whether the block, or a quote or item around it, has spaces of its own before it. An item above it that
/// gets narrower takes it in, also when only that item moves.
fn is_indented(text: &str, piece: &Piece) -> bool {
    let start = piece.range.start as usize;
    let is_around = |level: &Level| matches!(level, Level::Item(item) if !item.starts);
    let is_start = |level: &Level| matches!(level, Level::Item(item) if item.starts);
    let levels = &piece.levels;
    let own = levels.iter().position(is_start).unwrap_or(levels.len());
    let mut counts = (0..=own).filter(|count| !levels.get(*count).is_some_and(is_around));
    counts.any(|count| {
        let outer = Piece {
            levels: levels[..count].to_vec(),
            kind: PieceKind::Paragraph,
            ..piece.clone()
        };
        text[start + outer.line_prefix(text, start)..].starts_with([' ', '\t'])
    })
}

/// What is wrong after the key with `range` selected.
fn problem(key: Key, text: &str, split: &Split, range: ByteRange) -> Option<String> {
    let shifted = key.over(text, split, range)?;
    let made = &shifted.edited.made;
    let Some(after) = made.apply(text) else {
        return Some(format!("{key:?}: the range does not fit in {text:?}"));
    };
    let problem = |what: &str| {
        let before = marked(text, range);
        Some(format!("{key:?}: {what}\n{before:?}\n{after:?}"))
    };
    for (was, is) in [
        (range.start, shifted.range.start),
        (range.end, shifted.range.end),
    ] {
        let (was, is) = (was as usize, is as usize);
        if !after.is_char_boundary(is) || is_inside_crlf(&after, is) {
            return problem("an end is inside a character");
        }
        if letters(&text[..was]) != letters(&after[..is]) {
            return problem("an end is elsewhere");
        }
    }
    let mut pieces = split.clone();
    pieces.update(&after, made);
    if pieces != nagira_markdown::split(&after) {
        return problem("other pieces");
    }
    let was = split.pieces.iter().map(|piece| look(text, split, piece));
    let is = pieces
        .pieces
        .iter()
        .map(|piece| look(&after, &pieces, piece));
    if !was.eq(is) {
        return problem("other blocks");
    }
    // A tab is as wide as its place on the line says, so the levels after it can change.
    if text.contains('\t') || split.pieces.iter().any(|piece| is_indented(text, piece)) {
        return None;
    }
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    for (was, is) in split.pieces.iter().zip(&pieces.pieces) {
        let (levels, now) = (was.levels.len(), is.levels.len());
        let is_moved = match key {
            Tab => now == levels + 1,
            Untab => now + 1 == levels,
        };
        if now != levels && !(is_moved && was.levels.iter().any(is_item)) {
            return problem("a block is on another level");
        }
        if was.quotes() != is.quotes() {
            return problem("a block is in another quote");
        }
    }
    None
}

/// What is different when the only block that is selected is one that Tab works on without a selection.
fn other_than_one(key: Key, text: &str, split: &Split, piece: usize) -> Option<String> {
    let at = Spot {
        text,
        ending: dominant(text),
        split,
        piece,
    };
    let content = split.pieces[piece].content;
    if !matches!(split.pieces[piece].levels.last(), Some(Level::Item(_))) {
        return None;
    }
    let one = key.on_one(at, content.end);
    let shifted = key.over(text, split, content)?;
    (one.as_ref() != Some(&shifted.edited))
        .then(|| format!("{key:?} {piece} in {text:?}: {shifted:?}, not {one:?}"))
}

#[test]
fn files_keep_their_text() {
    for (name, text) in files() {
        let split = split(&text);
        let count = split.pieces.len();
        for (from, to) in [(0, count), (count / 4, count / 2), (count / 3, count)] {
            if from < to {
                let start = split.pieces[from].content.start;
                let range = ByteRange::new(start, split.pieces[to - 1].content.end);
                for key in [Tab, Untab] {
                    assert_eq!(problem(key, &text, &split, range), None, "{name}");
                }
            }
        }
    }
}

/// Nested documents as the items of a list, in one more item or not, with any blank lines between them.
fn lists() -> impl Strategy<Value = String> {
    let marker = prop::sample::select(vec!["- ", "* ", "1. ", "9. ", "-   "]);
    let inner = prop::collection::vec((nested_with(NONE), any::<bool>()), 2..5);
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    (inner, marker, any::<bool>(), ending).prop_map(|(items, marker, is_inside, ending)| {
        let mut out = String::from(if is_inside { "7. x\n" } else { "" });
        let outer = if is_inside { "   " } else { "" };
        for (text, has_blank) in items {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            for (line, text) in text.trim_end().split('\n').enumerate() {
                let indent = " ".repeat(marker.len());
                let prefix = if line == 0 { marker } else { &indent };
                out.push_str([outer, prefix, text].concat().trim_end());
                out.push('\n');
            }
            out.push_str(if has_blank { "\n" } else { "" });
        }
        out.replace('\n', ending)
    })
}

/// No line is as far down as this, so none is without its markers.
const NONE: std::ops::Range<usize> = 1000..1001;

/// What is wrong after the keys with the text between two places selected, with all of it, and with one block.
fn any_problem(text: &str, from: usize, to: usize) -> Option<String> {
    let places: Vec<usize> = (0..=text.len())
        .filter(|at| text.is_char_boundary(*at) && !is_inside_crlf(text, *at))
        .collect();
    let (from, to) = (places[from % places.len()], places[to % places.len()]);
    let cut = ByteRange::new(from.min(to) as u32, from.max(to) as u32);
    let all = ByteRange::new(0, text.len() as u32);
    let split = split(text);
    [Tab, Untab].into_iter().find_map(|key| {
        let several = [cut, all]
            .into_iter()
            .find_map(|range| problem(key, text, &split, range));
        let mut pieces = 0..split.pieces.len();
        several.or_else(|| pieces.find_map(|piece| other_than_one(key, text, &split, piece)))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn a_bullet_list_changes_only_its_indent(
        steps in prop::collection::vec(0..4_usize, 1..12),
        from in any::<usize>(),
        to in any::<usize>(),
    ) {
        let mut depths = Vec::new();
        for step in steps {
            let deepest = depths.last().map_or(0, |depth| depth + 1);
            depths.push(step.min(deepest));
        }
        let (from, to) = (from % depths.len(), to % depths.len());
        let (from, to) = (from.min(to), from.max(to));
        let (text, words) = list(&depths);
        let range = |words: &[usize]| ByteRange::new(words[from] as u32, words[to] as u32 + 2);
        for key in [Tab, Untab] {
            let (wanted, has_all) = moved(key, &depths, from, to);
            let (expected, places) = list(&wanted);
            let shifted = key.over(&text, &split(&text), range(&words));
            prop_assert_eq!(shifted.is_none(), wanted == depths);
            let Some(shifted) = shifted else { continue };
            let after = shifted.edited.made.apply(&text).expect("the range fits");
            prop_assert_eq!(marked(&after, shifted.range), marked(&expected, range(&places)));
            // Items that came out take the ones below them along, so only Tab can be taken back.
            if has_all && matches!(key, Tab) {
                let again = Untab.over(&after, &split(&after), shifted.range).expect("they move");
                prop_assert_eq!(again.edited.made.apply(&after), Some(text.clone()));
                prop_assert_eq!(again.range, range(&words));
            }
        }
    }

    #[test]
    fn a_nested_document_keeps_its_blocks(text in nested(), from in any::<usize>(), to in any::<usize>()) {
        prop_assert_eq!(any_problem(&text, from, to), None);
    }

    #[test]
    fn a_list_of_anything_keeps_its_blocks(text in lists(), from in any::<usize>(), to in any::<usize>()) {
        prop_assert_eq!(any_problem(&text, from, to), None);
    }
}
