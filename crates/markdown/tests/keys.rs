//! Enter, Backspace, Delete and Tab at every place of nested documents keep all of their text.

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::edit::{
    Edited, Kept, Shown, Spot, backspace_at_start, backspace_on_row, delete, delete_at_end,
    delete_between, delete_on_row, enter, enter_on_row, hard_break, indent, insert, insert_on_row,
    read, unindent,
};
use nagira_markdown::{Piece, PieceKind, Split, split};
use proptest::prelude::*;

mod common;

/// The text that shows in each piece, without spaces. Rules have none.
fn words(text: &str, split: &Split) -> Vec<String> {
    let piece = |piece: &Piece| -> String {
        if matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_)) {
            let shown = read(text, piece, &split.definitions).shown;
            // A formula can become text, so it counts with its source.
            let of = |shown: &Shown<'_>| {
                let source = &text[shown.range.clone()];
                if source.starts_with('$') {
                    source.to_owned()
                } else {
                    shown.text.to_string()
                }
            };
            return shown.iter().map(of).collect();
        }
        if piece.kind == PieceKind::Rule {
            return String::new();
        }
        let end = piece.content.end as usize;
        let mut out = String::new();
        let mut at = piece.content.start as usize;
        for line in text[at..end].split_inclusive(['\r', '\n']) {
            let prefix = piece.line_prefix(text, at).min(line.len());
            out.push_str(&line[prefix..]);
            at += line.len();
        }
        out
    };
    // A line of only quote markers looks the same as an empty one.
    let is_word = |text: &char| !text.is_whitespace() && *text != '>';
    let without_spaces = |text: String| text.chars().filter(is_word).collect::<String>();
    split.pieces.iter().map(piece).map(without_spaces).collect()
}

/// Whether a line break in `text`, whose piece shows `words`, can make something else than text of what
/// comes after it.
fn is_markdown(text: &str, words: &str) -> bool {
    if words.contains("~~~") || words.contains("```") {
        return true;
    }
    // A letter right behind a bare `-` makes text of the item, also of a fence in it, whose language shows then.
    ["[", "<", "&", "\\", "=", "~~~ ", "```m"]
        .iter()
        .any(|word| text.contains(word))
}

struct Press<'a> {
    text: &'a str,
    split: &'a Split,
    piece: usize,
    name: &'static str,
}

impl Press<'_> {
    fn spot(&self) -> Spot<'_> {
        Spot {
            text: self.text,
            ending: dominant(self.text),
            split: self.split,
            piece: self.piece,
        }
    }

    fn check(&self, edited: Option<Edited>) -> Result<(), String> {
        let Some(edited) = edited else {
            return Ok(());
        };
        let text = self.text;
        let after = edited.made.apply(text).ok_or("the range does not fit")?;
        let problem = |what: String| {
            Err(format!(
                "{} in piece {}: {what}\n{text:?}\n{after:?}",
                self.name, self.piece
            ))
        };
        let caret = edited.caret as usize;
        if !after.is_char_boundary(caret) || is_inside_crlf(&after, caret) {
            return problem(format!("the caret is at {caret}"));
        }
        let mut pieces = self.split.clone();
        pieces.update(&after, &edited.made);
        if pieces != split(&after) {
            return problem("other pieces".into());
        }
        let was = words(text, self.split);
        let is = words(&after, &pieces);
        // Moving an item changes nothing that shows.
        let piece = self.split.pieces.get(self.piece);
        let is_code = piece.is_some_and(|piece| matches!(piece.kind, PieceKind::Code(_)));
        if self.name.contains("tab") && !is_code {
            return if was == is {
                Ok(())
            } else {
                problem(format!("other blocks: {was:?} {is:?}"))
            };
        }
        // Text that comes to the start of a line there can be a marker or a fence.
        let is_marker = |text: char| "#-*+_~`\\.$".contains(text) || text.is_ascii_digit();
        let without_markers = |words: Vec<String>| words.concat().replace(is_marker, "");
        let (was, is) = (without_markers(was), without_markers(is));
        let count = |text: &str| text.matches('é').count();
        // A letter on the line of a fence is its language.
        if self.name.starts_with("type") && !is_code && count(&is) != count(&was) + 1 {
            return problem("the letter does not show".into());
        }
        if self.name == "delete a letter" {
            let (first, last) = (self.spot().block_start(), self.spot().block_end());
            // Below an item without text, more of it comes without a blank line.
            let below = &text[last..];
            let is_same = after.ends_with(below)
                || is.len() < was.len()
                    && after.ends_with(below.trim_start_matches(['\r', '\n', ' ', '\t', '>']));
            if !after.starts_with(&text[..first]) || !is_same {
                return problem("bytes outside the block".into());
            }
        }
        let is_same = if self.name == "delete a letter" {
            is.chars().count() == was.chars().count() - 1
        } else {
            is.replace('é', "") == was.replace('é', "")
        };
        if !is_same {
            return problem("other text".into());
        }
        Ok(())
    }
}

/// The places in a piece where the caret can be: before and after what shows.
fn places(text: &str, piece: &Piece, split: &Split) -> Vec<u32> {
    let content = piece.content;
    if !matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_)) {
        // The start and the end of each line, blank ones too.
        let code = &text[content.start as usize..content.end as usize];
        let breaks = code.match_indices(['\r', '\n']);
        let sides = breaks.flat_map(|(at, _)| [at, at + 1]);
        let sides = sides.map(|at| content.start as usize + at);
        let sides = sides.filter(|at| !is_inside_crlf(text, *at));
        let mut places: Vec<_> = sides.map(|at| at as u32).collect();
        places.extend([content.start, content.end]);
        return places;
    }
    let shown = read(text, piece, &split.definitions).shown;
    let ends = shown.iter().map(|shown| shown.range.end as u32);
    std::iter::once(content.start).chain(ends).collect()
}

fn check(text: &str) -> Result<(), String> {
    let split = split(text);
    let words = words(text, &split);
    for (index, piece) in split.pieces.iter().enumerate() {
        let source = &text[piece.range.start as usize..piece.range.end as usize];
        let is_text = matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_));
        // Such inline code has a line in it that reads as a fence.
        let has_fence = is_text && source.contains("```");
        let is_markdown = has_fence || is_markdown(text, &words[index]);
        let press = |name| Press {
            text,
            split: &split,
            piece: index,
            name,
        };
        let any = press("");
        let spot = any.spot();
        for caret in places(text, piece, &split) {
            press("tab").check(indent(spot, caret))?;
            press("shift+tab").check(unindent(spot, caret))?;
            if !is_markdown {
                let place = ByteRange::new(caret, caret);
                press("type").check(insert(spot, place, "é", &Kept::default()))?;
                press("enter").check(enter(spot, caret))?;
                check_rejoined(spot, caret)?;
                press("shift+enter").check(hard_break(spot, caret))?;
            }
        }
        if !is_markdown {
            for range in letters(text, piece, &split) {
                press("delete a letter").check(Some(delete(spot, range, &Kept::default())))?;
            }
            check_retyped(spot, &words)?;
            check_entered(spot, &words)?;
            press("backspace").check(backspace_at_start(spot, None))?;
            press("delete").check(delete_at_end(spot, None))?;
        }
    }
    check_rows(text, &split, &words)
}

/// Splits text and joins it again, which has to show the same text, with the spaces that went.
fn check_rejoined(at: Spot<'_>, caret: u32) -> Result<(), String> {
    let Some((parted, gap)) = enter(at, caret).and_then(|edited| {
        let gap = edited.kept.gap?;
        Some((edited.made.apply(at.text)?, gap))
    }) else {
        return Ok(());
    };
    let shown = |text: &str, split: &Split, piece: usize| -> String {
        let shown = read(text, &split.pieces[piece], &split.definitions).shown;
        let shown = shown.iter().map(|shown| shown.text.as_ref());
        shown.collect::<String>().replace('\n', " ")
    };
    let split = split(&parted);
    let below = Spot {
        text: &parted,
        split: &split,
        piece: at.piece,
        ..at
    };
    // A part can be read as something else on its own, such as a row of a table.
    let is_text = |piece: usize| {
        let piece = split.pieces.get(piece);
        piece
            .is_some_and(|piece| matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_)))
    };
    let was = shown(at.text, at.split, at.piece);
    if !is_text(at.piece) || !is_text(at.piece + 1) {
        return Ok(());
    }
    let parts = [
        &shown(&parted, &split, at.piece),
        &gap.before,
        &gap.after,
        &shown(&parted, &split, at.piece + 1),
    ];
    if parts.map(String::as_str).concat() != was {
        return Ok(());
    }
    let Some(edited) = delete_at_end(below, Some(&gap)) else {
        return Ok(());
    };
    let joined = edited.made.apply(&parted).ok_or("the range does not fit")?;
    let after = nagira_markdown::split(&joined);
    let is = shown(&joined, &after, at.piece);
    // Lines that are indented differently can be read as something else, with the spaces or without.
    let plain = delete_at_end(below, None).and_then(|edited| edited.made.apply(&parted));
    let plain = plain.ok_or("the parts join only with the spaces")?;
    let is_text =
        |piece: &Piece| matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_));
    let after_plain = nagira_markdown::split(&plain);
    if !is_text(&after_plain.pieces[at.piece])
        || shown(&plain, &after_plain, at.piece).replace(' ', "") != was.replace(' ', "")
    {
        return Ok(());
    }
    // A space would make a list or heading of a line that has only its marker.
    let start = joined[..edited.caret as usize].trim_end();
    if start.ends_with(['*', '-', '+', '#', '.', ')']) {
        let words = |text: &str| text.replace(' ', "");
        return if words(&is) == words(&was) {
            Ok(())
        } else {
            Err(format!("a marker: {parted:?} {joined:?}"))
        };
    }
    if was != is {
        return Err(format!(
            "split at {caret} and joined: {was:?} {is:?}\n{:?}\n{parted:?}\n{joined:?}",
            at.text
        ));
    }
    Ok(())
}

/// Deletes the only letter of a block and types another, which has to be where that one was.
fn check_retyped(at: Spot<'_>, words: &[String]) -> Result<(), String> {
    let piece = &at.split.pieces[at.piece];
    let letters = letters(at.text, piece, at.split);
    // Known issues 22 and 23: the empty line is in the code above, or its indent makes code of text.
    let above = at.piece.checked_sub(1);
    let is_below_open = above.is_some_and(|above| {
        let kind = at.split.pieces[above].kind;
        matches!(kind, PieceKind::Code(Some(fence)) if !fence.closed)
    });
    let is_indented = at.text[at.block_start()..].starts_with("    ");
    if is_below_open || is_indented {
        return Ok(());
    }
    if letters.len() != 1 || words[at.piece].chars().count() != 1 {
        return Ok(());
    }
    let gone = delete(at, letters[0], &Kept::default());
    let text = gone.made.apply(at.text).ok_or("the range does not fit")?;
    let split = split(&text);
    // Without the block, what is around it can be read as something else.
    let others = |mut words: Vec<String>| {
        words.retain(|words| !words.is_empty());
        words
    };
    let mut rest = words.to_vec();
    rest[at.piece].clear();
    if others(rest) != others(self::words(&text, &split)) {
        return Ok(());
    }
    let typed = match Spot::find(&text, at.ending, &split, gone.caret) {
        Some(at) => insert(at, ByteRange::new(gone.caret, gone.caret), "é", &gone.kept),
        None => insert_on_row(&text, at.ending, &split, gone.caret, "é", &gone.kept),
    };
    let typed = typed.ok_or("the letter was not written")?;
    let after = typed.made.apply(&text).ok_or("the range does not fit")?;
    let mut wanted = words.to_vec();
    "é".clone_into(&mut wanted[at.piece]);
    let is = self::words(&after, &nagira_markdown::split(&after));
    if others(is) != others(wanted) || !after[..typed.caret as usize].ends_with('é') {
        return Err(format!("typed again: {:?}\n{text:?}\n{after:?}", at.text));
    }
    Ok(())
}

/// Presses Enter at the end of a block and types a letter, which has to come between that block and the next.
fn check_entered(at: Spot<'_>, words: &[String]) -> Result<(), String> {
    let end = at.split.pieces[at.piece].content.end;
    // Known issue 24: a line of code that has only `>` is taken for a blank one.
    let is_marks = |piece: &Piece| {
        let line = at.text[piece.content.start as usize..]
            .split(['\r', '\n'])
            .next();
        piece.kind == PieceKind::Code(None)
            && line.is_some_and(|line| line.trim_matches([' ', '\t', '>']).is_empty())
    };
    // Known issue 23: a blank line above makes code of a row with four spaces before it.
    let is_indented = |piece: &Piece| {
        let is_table = at.split.pieces[at.piece].kind == PieceKind::Table;
        is_table && at.text[piece.range.start as usize..].starts_with("    ")
    };
    let next = at.split.pieces.get(at.piece + 1);
    if next.is_some_and(|next| is_marks(next) || is_indented(next)) {
        return Ok(());
    }
    let Some(entered) = enter(at, end).filter(|_| !words[at.piece].is_empty()) else {
        return Ok(());
    };
    let text = entered
        .made
        .apply(at.text)
        .ok_or("the range does not fit")?;
    let split = split(&text);
    let caret = entered.caret;
    let typed = match Spot::find(&text, at.ending, &split, caret) {
        Some(at) => insert(at, ByteRange::new(caret, caret), "é", &entered.kept),
        None => insert_on_row(&text, at.ending, &split, caret, "é", &entered.kept),
    };
    let typed = typed.ok_or("the letter was not written")?;
    let after = typed.made.apply(&text).ok_or("the range does not fit")?;
    let is = self::words(&after, &nagira_markdown::split(&after));
    let (above, below) = words.split_at(at.piece + 1);
    let wanted = [&above.concat(), "é", &below.concat()].concat();
    let is_code = matches!(
        at.split.pieces[at.piece].kind,
        PieceKind::Code(_) | PieceKind::Html
    );
    if is.concat() != wanted || (!is_code && !is.contains(&"é".to_owned())) {
        return Err(format!("entered: {:?}\n{text:?}\n{after:?}", at.text));
    }
    Ok(())
}

/// Presses the keys on each empty row.
fn check_rows(text: &str, split: &Split, words: &[String]) -> Result<(), String> {
    let mut at = 0;
    for line in text.split_inclusive(['\r', '\n']) {
        let row = line.trim_end_matches(['\r', '\n']);
        let caret = at + row.len();
        at += line.len();
        let inside = split.pieces.iter().position(|piece| {
            let content = piece.content.start as usize..=piece.content.end as usize;
            content.contains(&caret)
        });
        let is_row = row.trim_matches([' ', '>']).is_empty();
        if !is_row
            || inside.is_some()
            || is_inside_crlf(text, caret)
            || is_markdown(text, &words.concat())
        {
            continue;
        }
        let press = |name| Press {
            text,
            split,
            piece: 0,
            name,
        };
        let (ending, caret) = (dominant(text), caret as u32);
        let kept = Kept::default();
        press("type on a row").check(insert_on_row(text, ending, split, caret, "é", &kept))?;
        press("enter on a row").check(enter_on_row(text, ending, caret))?;
        press("backspace on a row").check(backspace_on_row(text, ending, split, caret))?;
        press("delete on a row").check(delete_on_row(text, ending, split, caret))?;
    }
    Ok(())
}

/// The letters of a paragraph or heading.
fn letters(text: &str, piece: &Piece, split: &Split) -> Vec<ByteRange> {
    if !matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_)) {
        return Vec::new();
    }
    let shown = read(text, piece, &split.definitions).shown;
    let letters = shown
        .iter()
        .filter(|shown| shown.text.chars().all(char::is_alphabetic));
    let letters = letters.filter(|shown| !shown.text.is_empty());
    letters
        .map(|shown| ByteRange::new(shown.range.start as u32, shown.range.end as u32))
        .collect()
}

#[test]
fn tab_keeps_the_text_of_every_short_file() {
    for (name, text) in common::files() {
        if text.len() < 8 * 1024 {
            check(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn keys_keep_the_text_of_a_nested_document(text in common::nested()) {
        prop_assert_eq!(check(&text), Ok(()));
    }
}

/// Text of which a part can become a formula, an image, a link or code once the next block is joined to it.
fn halves() -> impl Strategy<Value = String> {
    let parts = [
        "a", "b1", "$", "$$", "$`", "`$", "`", "``", "![", "[", "](u)", "]", "*", "**", "~~",
        "<i ", ">", "\\", " ", " ", "5", "|", "(", "é",
    ];
    let words = prop::collection::vec(prop::sample::select(parts.to_vec()), 1..7);
    let block = (
        prop::sample::select(vec!["", "", "# ", "- ", "> ", "- > "]),
        words,
    )
        .prop_map(|(marker, words)| format!("{marker}{}", words.concat()));
    prop::collection::vec(block, 2..4).prop_map(|blocks| blocks.join("\n\n"))
}

/// Deletes from the end of each piece to the start of the next one, with each of the keys that do so.
fn check_joined(text: &str) -> Result<(), String> {
    let letters =
        |text: &str| -> String { text.chars().filter(|char| char.is_alphanumeric()).collect() };
    let split = split(text);
    let ending = dominant(text);
    let spot = |piece| Spot {
        text,
        ending,
        split: &split,
        piece,
    };
    for (piece, pair) in split.pieces.windows(2).enumerate() {
        let is_text =
            |piece: &Piece| matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_));
        if !pair.iter().all(is_text) {
            continue;
        }
        let range = ByteRange::new(pair[0].content.end, pair[1].content.start);
        let edits = [
            backspace_at_start(spot(piece + 1), None),
            delete_at_end(spot(piece), None),
            delete_between(text, ending, &split, range),
        ];
        for edited in edits.into_iter().flatten() {
            let after = edited.made.apply(text).ok_or("the range does not fit")?;
            if letters(&after) != letters(text) {
                return Err(format!("{after:?} from {text:?}"));
            }
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn joined_blocks_keep_their_letters(text in halves()) {
        prop_assert_eq!(check_joined(&text), Ok(()));
    }
}
