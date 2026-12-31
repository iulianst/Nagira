//! Random changes in the code of a closed block: the block has the wanted code after them, and all else is as it was.

use nagira_core::ByteRange;
use nagira_core::history::Change;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{CodeChange, Fenced, Spot};
use nagira_markdown::{Block, Piece, Split, parse, split};
use proptest::prelude::*;

use super::common::blocks::ENDINGS;
use super::common::{files, nested};
use super::document::{Document, document};
use super::field::{is_code, read, with_newlines};

/// The closed blocks of `text`.
fn blocks<'a>(text: &'a str, split: &'a Split) -> impl Iterator<Item = Fenced<'a>> {
    let ending = dominant(text);
    (0..split.pieces.len()).filter_map(move |piece| {
        Fenced::new(Spot {
            text,
            ending,
            split,
            piece,
        })
    })
}

/// The code of the closed blocks that Read mode shows. A long one is not a block that can be changed.
fn codes(blocks: &[Block<'_>], text: &str, out: &mut Vec<String>) {
    for block in blocks {
        match block {
            Block::CodeBlock {
                closed: true,
                text: code,
                range,
                info: Some(_),
                ..
            } if text[range.start as usize..].starts_with(['`', '~', ' ', '\t']) => {
                out.push(with_newlines(code));
            }
            Block::Quote { blocks, .. } => codes(blocks, text, out),
            Block::List { items, .. } => {
                for item in items {
                    codes(&item.blocks, text, out);
                }
            }
            _ => {}
        }
    }
}

/// Checks the code and the places of each closed block of `text`.
fn check_places(text: &str) -> Result<(), String> {
    let split = split(text);
    let mut wanted = Vec::new();
    codes(&parse(text), text, &mut wanted);
    let mut wanted = wanted.into_iter();
    for fenced in blocks(text, &split) {
        let code = fenced.code();
        // Between them are the blocks that are cut in pieces.
        if !wanted.by_ref().any(|wanted| is_code(&wanted, code, true)) {
            return Err(format!("{code:?} is not what Read mode has"));
        }
        for (at, byte) in code.bytes().enumerate() {
            let place = fenced.place(at as u32);
            let found = text.as_bytes()[place as usize];
            let is_same = match byte {
                b'\n' => matches!(found, b'\r' | b'\n'),
                _ => found == byte,
            };
            // The columns of a tab that is partly indent are at its start.
            let is_column = byte == b' ' && found == b'\t';
            if !(is_same && fenced.at(place) == at as u32
                || is_column && fenced.at(place) <= at as u32)
            {
                return Err(format!("byte {at} of {code:?} is not at {place}"));
            }
        }
        if fenced.at(fenced.place(code.len() as u32)) != code.len() as u32 {
            return Err(format!("the end of {code:?} is somewhere else"));
        }
    }
    Ok(())
}

/// `text` with each line break written as one of `endings`, in turn.
fn with_endings(text: &str, endings: &[&str]) -> String {
    let text = with_newlines(text);
    let mut out = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push_str(endings[index % endings.len()]);
        }
        out.push_str(line);
    }
    out
}

/// The changes between the places that `picks` choose in `code`. Every second place is the start or the end of a line.
fn changes_at(code: &str, picks: &[(usize, usize, &str)]) -> Vec<CodeChange> {
    let all: Vec<usize> = (0..=code.len())
        .filter(|&at| code.is_char_boundary(at))
        .collect();
    let is_edge = |at: &usize| {
        code[..*at].is_empty()
            || code[..*at].ends_with('\n')
            || code[*at..].is_empty()
            || code[*at..].starts_with('\n')
    };
    let edges: Vec<usize> = all.iter().copied().filter(is_edge).collect();
    let place = |pick: usize| {
        let places = if pick.is_multiple_of(2) { &all } else { &edges };
        places[pick / 2 % places.len()]
    };
    let mut places: Vec<usize> = picks
        .iter()
        .flat_map(|pick| [place(pick.0), place(pick.1)])
        .collect();
    places.sort_unstable();
    let ranges = places.chunks(2).zip(picks);
    ranges
        .map(|(range, pick)| CodeChange {
            range: ByteRange::new(range[0] as u32, range[1] as u32),
            text: pick.2.to_owned(),
        })
        .collect()
}

/// `code` with `changes`.
fn with_changes(code: &str, changes: &[CodeChange]) -> String {
    let (mut out, mut from) = (String::new(), 0);
    for change in changes {
        out.push_str(&code[from..change.range.start as usize]);
        out.push_str(&with_newlines(&change.text));
        from = change.range.end as usize;
    }
    out + &code[from..]
}

/// Whether a line of `code` can be a closing fence.
fn has_fence(code: &str) -> bool {
    code.split('\n').any(|line| {
        let line = line.trim();
        line.starts_with(['`', '~']) && line.trim_matches(['`', '~']).is_empty()
    })
}

/// The lines of `text`, with their line breaks.
fn lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(end) = rest.find(['\r', '\n']) {
        let end = end
            + if rest[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
        lines.push(&rest[..end]);
        rest = &rest[end..];
    }
    lines.push(rest);
    lines
}

/// Checks that each line of the code that no change is on has all of its bytes, its start and its line break too.
fn keeps_lines(text: &str, after: &str, fenced: &Fenced<'_>, changes: &[CodeChange]) -> bool {
    let first = lines(&text[..fenced.place(0) as usize]).len() - 1;
    let (old, new) = (lines(text), lines(after));
    let (mut start, mut number) = (0, first);
    let mut is_kept = true;
    for line in fenced.code().split('\n') {
        let end = start + line.len();
        let is_changed = |change: &CodeChange| {
            change.range.start as usize <= end && start <= change.range.end as usize
        };
        if !changes.iter().any(is_changed) {
            let above = changes
                .iter()
                .filter(|change| (change.range.end as usize) < start);
            let moved: isize = above
                .map(|change| {
                    let code =
                        &fenced.code()[change.range.start as usize..change.range.end as usize];
                    let new = with_newlines(&change.text);
                    new.matches('\n').count().cast_signed()
                        - code.matches('\n').count().cast_signed()
                })
                .sum();
            let new = new.get(number.strict_add_signed(moved));
            is_kept &= new.is_some_and(|new| {
                // Below a CR, the LF of a blank line becomes a CRLF.
                new.starts_with(old[number]) || old[number] == "\n" && *new == "\r\n"
            });
        }
        (start, number) = (end + 1, number + 1);
    }
    is_kept
}

/// Checks that the bytes between two changes are the same in `after`, whose block is `new`.
fn keeps_between(
    (text, fenced): (&str, &Fenced<'_>),
    (after, new): (&str, &Fenced<'_>),
    changes: &[CodeChange],
) -> bool {
    // A line that gets its first text can get more blanks before that. The line breaks are for `keeps_lines`.
    let read = |text: &str, fenced: &Fenced<'_>, start: usize, end: usize| {
        let [start, end] = [start, end].map(|at| fenced.place(at as u32) as usize);
        let between = with_newlines(&text[start..end]);
        // Of two lines that are one now, either line break can be left.
        let between = between.strip_prefix('\n').unwrap_or(&between);
        between.trim_end_matches([' ', '\t', '>']).to_owned()
    };
    let mut moved = 0;
    changes.windows(2).all(|two| {
        let gone = &two[0].range;
        let (start, end) = (gone.end as usize, two[1].range.start as usize);
        moved +=
            with_newlines(&two[0].text).len().cast_signed() - (gone.len() as usize).cast_signed();
        let [new_start, new_end] = [start, end].map(|at| at.strict_add_signed(moved));
        let old = read(text, fenced, start, end);
        // With other text before it, or without a part of it, a tab that is partly indent has another width.
        let is_line_start = |code: &str| code.is_empty() || code.ends_with('\n');
        let is_whole =
            is_line_start(&fenced.code()[..start]) && is_line_start(&new.code()[..new_start]);
        let is_tab = old.starts_with('\t') && !is_whole;
        is_tab || old == read(after, new, new_start, new_end)
    })
}

/// What `text` can be if only the bytes of `changes` go and come, or whole lines go. Where one of these is right, nothing
/// else may be written.
fn plain_edits(text: &str, fenced: &Fenced<'_>, changes: &[CodeChange]) -> Vec<String> {
    let has_break = |change: &CodeChange| change.text.contains(['\r', '\n']);
    // Two that touch are one change, which starts on the line of the first.
    let is_touching = |two: &[CodeChange]| two[0].range.end == two[1].range.start;
    // What is the same at an end of a change is no part of it.
    let is_partly_same = |change: &CodeChange| {
        let old = &fenced.code()[change.range.start as usize..change.range.end as usize];
        let [old, new] = [old, &change.text].map(|text| [text.chars().next(), text.chars().last()]);
        old[0].is_some() && (old[0] == new[0] || old[1] == new[1])
    };
    if changes.windows(2).any(is_touching)
        || changes
            .iter()
            .any(|change| has_break(change) || is_partly_same(change))
    {
        return Vec::new();
    }
    let code = fenced.code();
    let line_start = |at: usize| text[..at].rfind(['\r', '\n']).map_or(0, |at| at + 1);
    let below = |at: usize| at + lines(&text[at..])[0].len();
    let is_start = |at: usize| code[..at].is_empty() || code[..at].ends_with('\n');
    let is_end = |at: usize| code[at..].is_empty() || code[at..].starts_with('\n');
    let mut plain = vec![(String::new(), 0)];
    for change in changes {
        let (from, to) = (change.range.start as usize, change.range.end as usize);
        let [start, end] = [from, to].map(|at| fenced.place(at as u32) as usize);
        let mut ways = vec![(start, end)];
        if change.text.is_empty() && is_start(from) && is_start(to) {
            ways.push((line_start(start), line_start(end)));
        }
        if change.text.is_empty() && is_end(from) && is_end(to) {
            ways.push((below(start), below(end)));
        }
        plain = plain
            .iter()
            .flat_map(|(made, at)| {
                let ways = ways.iter().filter(|way| *at <= way.0);
                ways.map(move |way| ([made, &text[*at..way.0], &change.text].concat(), way.1))
            })
            .collect();
    }
    plain
        .into_iter()
        .map(|(made, at)| made + &text[at..])
        .collect()
}

/// How many bytes go and come between the first and the last that differ.
fn changed_bytes(before: &str, after: &str) -> usize {
    let change = Change::between(before, after, 0);
    change.map_or(0, |change| change.old.len() + change.new.len())
}

fn same_pieces(before: &Split, after: &Split) -> bool {
    let is_same =
        |(a, b): (&Piece, &Piece)| a.kind == b.kind && a.levels == b.levels && a.place == b.place;
    before.pieces.len() == after.pieces.len()
        && before.pieces.iter().zip(&after.pieces).all(is_same)
}

/// Whether the first closed block has the code `wanted` in `after`, and had `code` in `before`, with the same blocks.
fn reads_as(before: &str, code: &str, after: &str, wanted: &str) -> bool {
    let (split_before, split_after) = (split(before), split(after));
    let mut shown = Vec::new();
    codes(&parse(after), after, &mut shown);
    let (blocks_before, code_before) = read(before);
    let (blocks_after, code_after) = read(after);
    // Without front matter, the parser can say something else.
    let is_block = |block: &&String| block.starts_with("Start(CodeBlock");
    let is_read =
        blocks_before.iter().filter(is_block).count() == 1 && is_code(&code_before, code, true);
    blocks(after, &split_after)
        .next()
        .is_some_and(|new| new.code() == wanted)
        && shown.iter().any(|shown| is_code(shown, wanted, true))
        && (!is_read || blocks_after == blocks_before && is_code(&code_after, wanted, true))
        && same_pieces(&split_before, &split_after)
}

/// Makes the changes in the block of `text` and gives the text after them, or `None` if they are refused.
fn check_changes(text: &str, picks: &[(usize, usize, &str)]) -> Result<Option<String>, String> {
    let split_before = split(text);
    let Some(fenced) = blocks(text, &split_before).next() else {
        return Ok(None);
    };
    let changes = changes_at(fenced.code(), picks);
    let wanted = with_changes(fenced.code(), &changes);
    let caret = wanted.len() / 2;
    let caret = (caret..=wanted.len()).find(|&at| wanted.is_char_boundary(at));
    let caret = caret.unwrap_or_default() as u32;
    let Some(edited) = fenced.write(&changes, caret) else {
        // A line would close the block, or the front matter that the document starts like.
        let ends_front =
            |line: &str| text.starts_with(line) && wanted.lines().any(|is| is.trim_end() == line);
        return if has_fence(&wanted) || ends_front("---") || ends_front("+++") {
            Ok(None)
        } else {
            Err(format!("{changes:?} are refused"))
        };
    };
    let (made, caret_after) = edited.made.apart_at(text, edited.caret);
    let after = made.apply(text).ok_or("the range does not fit")?;
    let problem = |what: &str| Err(format!("{what}: {changes:?} give {after:?}"));
    let is_right = |after: &str| reads_as(text, fenced.code(), after, &wanted);
    if !is_right(&after) {
        return problem(&format!("not the code {wanted:?} in the same blocks"));
    }
    let split_after = split(&after);
    let new = blocks(&after, &split_after).next().ok_or("no block")?;
    if caret_after != new.place(caret) {
        return problem("the caret is somewhere else");
    }
    if !keeps_lines(text, &after, &fenced, &changes) {
        return problem("another line is changed");
    }
    if !keeps_between((text, &fenced), (&after, &new), &changes) {
        return problem("what is between two changes is another");
    }
    let plain = plain_edits(text, &fenced, &changes);
    let is_plain = plain.contains(&after);
    // A CR and an LF that meet would be one line break, so more is written there.
    let can_join = text.replace("\r\n", "").contains('\r') && text.contains('\n');
    let is_smaller = |plain: &&String| {
        !is_plain && !can_join && changed_bytes(text, plain) < changed_bytes(text, &after)
    };
    let mut smaller = plain.iter().filter(is_smaller);
    if let Some(right) = smaller.find(|plain| is_right(plain)) {
        return problem(&format!("{right:?} is right too"));
    }
    Ok(Some(after))
}

fn new_code() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "",
        "",
        "",
        "b",
        " ",
        "  a",
        "\t",
        "\n",
        "\n  c",
        "x\n",
        "x\r\n\r\n  y",
        " \nz",
        "é\r",
        "```",
        "~~~~",
        "`",
        "\n```\n",
        "---\n",
        "+++",
    ])
}

fn closed() -> impl Strategy<Value = Document> {
    document().prop_map(|mut document| {
        document.is_closed = true;
        document
    })
}

#[test]
fn the_code_of_the_fixtures_is_that_of_read_mode() {
    for (name, text) in files() {
        assert_eq!(check_places(&text), Ok(()), "{name}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn a_place_goes_there_and_back(
        text in prop_oneof![nested(), closed().prop_map(|document| document.text())],
        endings in prop::collection::vec(prop::sample::select(ENDINGS.to_vec()), 1..4),
    ) {
        let text = with_endings(&text, &endings);
        prop_assert_eq!(check_places(&text), Ok(()), "{:?}", text);
    }

    #[test]
    fn changes_stay_in_the_block(
        text in prop_oneof![3 => closed().prop_map(|document| document.text()), 1 => nested()],
        front in prop::sample::select(vec!["", "", "", "---\nt: x\n\n", "+++\na = 1\n\n"]),
        endings in prop::collection::vec(prop::sample::select(ENDINGS.to_vec()), 1..4),
        rounds in prop::collection::vec(
            prop::collection::vec((any::<usize>(), any::<usize>(), new_code()), 1..=4),
            1..4,
        ),
    ) {
        let mut text = with_endings(&[front, &text].concat(), &endings);
        for picks in rounds {
            match check_changes(&text, &picks) {
                Ok(after) => text = after.unwrap_or(text),
                Err(problem) => prop_assert!(false, "{text:?}: {problem}"),
            }
        }
    }
}
