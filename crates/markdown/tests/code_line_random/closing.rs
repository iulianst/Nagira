//! Lines of a formula that would close its block: the fences get longer, and nothing else is changed for that.

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{Edited, Spot};
use nagira_markdown::{Piece, split};
use proptest::prelude::*;

use super::Act;
use super::document::{Document, document};
use super::field::{Field, is_code, is_code_piece, read};

/// An act in the code that can make a line of marks.
fn act() -> impl Strategy<Value = Act> {
    let new = prop::sample::select(vec![
        "`",
        "~",
        "```",
        "~~~",
        "\n```",
        "\n~~~~\n",
        "x\n   `````  \n",
        "\n    ```",
        "\n```x",
        "````\n~~~",
        "\n",
        "a",
    ]);
    prop_oneof![
        6 => new.prop_map(Act::Put),
        2 => Just(Act::Delete),
        1 => Just(Act::Enter),
    ]
}

/// The edit that `act` makes in the only code of `text`, between the places `from` and `to` of `field`.
fn edited(text: &str, field: &Field, act: Act, (from, to): (usize, usize)) -> Option<Edited> {
    let split = split(text);
    let at = Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece: split.pieces.iter().position(is_code_piece)?,
    };
    let (from, to) = (field.places[from].0, field.places[to].0);
    let mut edited = act.edit(at, ByteRange::new(from as u32, to as u32))?;
    (edited.made, edited.caret) = edited.made.apart_at(text, edited.caret);
    Some(edited)
}

/// The bytes of the line at byte `at`.
fn line_at(text: &str, at: usize) -> std::ops::Range<usize> {
    super::line_start(text, at)..super::line_end(text, at)
}

/// The fence lines of the only code of `text`: the opening one, and the closing one if it has one.
fn fence_lines(text: &str) -> [std::ops::Range<usize>; 2] {
    let split = split(text);
    let piece: &Piece = split
        .pieces
        .iter()
        .find(|piece| is_code_piece(piece))
        .expect("code");
    let info = piece.language(text).expect("a fence");
    let block = text[..piece.range.end as usize].trim_end_matches(['\r', '\n', ' ', '\t', '>']);
    [
        line_at(text, info.start as usize),
        line_at(text, block.len()),
    ]
}

/// `line` with `count` marks in place of the ones it has.
fn with_marks(line: &str, mark: &str, count: usize) -> String {
    let start = line.find(mark).expect("a fence");
    let rest = line[start..].trim_start_matches(mark);
    [&line[..start], &mark.repeat(count), rest].concat()
}

/// How many marks `line` has.
fn marks_in(line: &str, mark: &str) -> usize {
    line.matches(mark).count()
}

/// Makes `act` in a formula, and checks it against the same act in a block whose fences are as long as they ever need.
fn make(text: &mut String, act: Act, from: usize, to: usize) -> Result<(), String> {
    let field = Field::of(text).ok_or("no field")?;
    let count = field.places.len();
    let mut range = (
        (from % count).min(to % count),
        (from % count).max(to % count),
    );
    if matches!(act, Act::Enter) {
        range.1 = range.0;
    }
    let [opening, closing] = fence_lines(text);
    let mark = &text[..split_info(text)][split_info(text) - 1..];
    let own = [&opening, &closing].map(|line| marks_in(&text[line.clone()], mark));
    // Marks in this number are in no line of the code.
    let long = 40;
    let wide = [
        &text[..opening.start],
        &with_marks(&text[opening.clone()], mark, long),
        &text[opening.end..closing.start],
        &with_marks(&text[closing.clone()], mark, long),
        &text[closing.end..],
    ]
    .concat();
    let wide_field = Field::of(&wide).ok_or("no field in the wide one")?;
    let in_wide = edited(&wide, &wide_field, act, range).ok_or("no edit in the wide one")?;
    let wide_after = in_wide.made.apply(&wide).ok_or("the range does not fit")?;
    let made = edited(text, &field, act, range).ok_or("no edit")?;
    let after = made.made.apply(text).ok_or("the range does not fit")?;
    let problem = |what: &str| {
        Err(format!(
            "{what}: {:?} gives {after:?} from {text:?}",
            made.made
        ))
    };

    // The code and the blocks are those that the edit gives where no line can close the block.
    let code = Field::of(&wide_after).ok_or("no field after it")?.read();
    if Field::of(&after).is_none_or(|field| field.read() != code)
        || !is_code(&read(&after).1, &code, true)
    {
        return problem(&format!("not the code {code:?}"));
    }
    if read(&after).0 != read(text).0 {
        return problem("other blocks");
    }
    // The lines are the same but for the marks, which are more only where they have to be.
    let inner = fence_lines(&wide_after);
    let longest = wide_after[inner[0].end..inner[1].start]
        .split(['\r', '\n'])
        .map(|line| {
            let rest = line.trim_start_matches([' ', '\t', '>']).trim_end();
            if rest.trim_start_matches(mark).is_empty() {
                rest.len()
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0);
    let lines = fence_lines(&after);
    let now = [&lines[0], &lines[1]].map(|line| marks_in(&after[line.clone()], mark));
    if now[0] > own[0].max(longest + 1) || now[1] != own[1].max(now[0]) {
        return problem("too many marks");
    }
    let same = [
        &after[..lines[0].start],
        &with_marks(&after[lines[0].clone()], mark, long),
        &after[lines[0].end..lines[1].start],
        &with_marks(&after[lines[1].clone()], mark, long),
        &after[lines[1].end..],
    ]
    .concat();
    if same != wide_after {
        return problem(&format!("more is changed than in {wide_after:?}"));
    }
    let more = now[0] - own[0];
    if made.caret as usize + long - own[0] != in_wide.caret as usize + more {
        return problem("the caret is elsewhere");
    }
    // Without a longer fence, the edit is that of other code.
    if more == 0 && made.made.text != in_wide.made.text {
        return problem("another edit");
    }
    *text = after;
    Ok(())
}

/// Where the language of the only code of `text` starts.
fn split_info(text: &str) -> usize {
    let split = split(text);
    let info = split.pieces.iter().find(|piece| is_code_piece(piece));
    info.and_then(|piece| piece.language(text))
        .map_or(1, |info| info.start as usize)
}

/// The document, with a formula in place of its code.
fn with_math(document: &Document) -> Option<String> {
    let marks = document.fence.filter(|_| document.is_closed)?;
    Some(
        document
            .text()
            .replacen(marks, &(marks.to_owned() + "math"), 1),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn no_line_of_a_formula_closes_its_block(
        document in document(),
        acts in prop::collection::vec((act(), 0..1000_usize, 0..1000_usize), 1..6),
    ) {
        let Some(mut text) = with_math(&document) else {
            return Ok(());
        };
        for (act, from, to) in acts {
            let before = text.clone();
            let made = make(&mut text, act, from, to);
            prop_assert!(made.is_ok(), "{act:?} in {before:?}: {made:?}");
        }
    }
}
