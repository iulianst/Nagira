//! Random edits of code in quotes and items: they change only that code, and write no bytes that they need not.

use nagira_core::ByteRange;
use nagira_core::history::Change;
use nagira_core::newline::dominant;
use nagira_markdown::edit::{
    Edited, Kept, Spot, backspace_at_start, delete, delete_at_end, delete_between, enter, insert,
    insert_on_row,
};
use nagira_markdown::{PIECE_LINES, split};
use proptest::prelude::*;

mod closing;
#[path = "../common/mod.rs"]
mod common;
mod document;
mod fenced;
mod field;

use document::{Around, document, indented};
use field::{At, Field, is_code, is_code_piece, line_end, line_start, read};

/// What is done in the code.
#[derive(Clone, Copy, Debug)]
enum Act {
    Put(&'static str),
    Delete,
    Enter,
}

impl Act {
    /// The edit of `range`, which is in the code at `at`.
    fn edit(self, at: Spot<'_>, range: ByteRange) -> Option<Edited> {
        match self {
            Self::Put(new) => insert(at, range, new, &Kept::default()),
            Self::Delete => Some(delete(at, range, &Kept::default())),
            Self::Enter => enter(at, range.start),
        }
    }

    /// What comes in place of what goes.
    const fn new_code(self) -> &'static str {
        match self {
            Self::Put(new) => new,
            Self::Delete => "",
            Self::Enter => "\n",
        }
    }
}

/// Makes `act` on the code between the places `from` and `to`, and says what it changed. An error says what is wrong.
fn make(text: &mut String, act: Act, from: usize, to: usize) -> Result<Option<Change>, String> {
    let Some(before) = Field::of(text) else {
        return Ok(None);
    };
    let place = |at: usize| before.places[at % before.places.len()];
    let (from, to) = (place(from).min(place(to)), place(from).max(place(to)));
    let to = if matches!(act, Act::Enter) { from } else { to };
    let split = split(text);
    let at = Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece: split
            .pieces
            .iter()
            .position(is_code_piece)
            .ok_or("no code")?,
    };
    let edited = act.edit(at, ByteRange::new(from.0 as u32, to.0 as u32));
    let after = check(text, &before, act, (from, to), &edited.ok_or("no edit")?)?;
    let change = Change::between(text, &after, from.0);
    *text = after;
    Ok(change)
}

/// Checks the edit that `act` between two places of the code `before` makes, and gives the text after it.
fn check(
    text: &str,
    before: &Field,
    act: Act,
    (from, to): (At, At),
    edited: &Edited,
) -> Result<String, String> {
    let (blocks, code) = read(text);
    if !is_code(&code, &before.read(), before.is_closed) {
        return Err(format!("the test reads {:?}, not {code:?}", before.read()));
    }
    let (made, caret) = edited.made.clone().apart_at(text, edited.caret);
    let after = made.apply(text).ok_or("the range does not fit")?;
    let problem = |what: &str| Err(format!("{what}: {made:?} gives {after:?}"));

    let wanted = before.read_with(from.1, to.1, act.new_code());
    let is_right = |text: &str| {
        let (blocks_after, code) = read(text);
        let field = Field::of(text);
        blocks_after == blocks
            && is_code(&code, &wanted, before.is_closed)
            && field.is_some_and(|field| field.read() == wanted)
    };
    if !is_right(&after) {
        return problem(&format!("not the code {wanted:?} in the same blocks"));
    }
    let caret = (caret as usize, from.1 + act.new_code().len());
    let field = Field::of(&after).ok_or("the code has no line")?;
    if !field.places.contains(&caret) {
        return problem(&format!("the caret is not at {caret:?}"));
    }
    let range = ByteRange::new(from.0 as u32, to.0 as u32);
    if !keeps_the_rest(text, act, range, made.range, &after) {
        return problem("more is changed");
    }
    let lines = |code: &str| code.matches('\n').count();
    let line = lines(&before.code[..from.1]) + lines(act.new_code());
    let is_blank = wanted
        .split('\n')
        .nth(line)
        .is_none_or(|line| line.trim().is_empty());
    let mut plain = plain_edits(text, before, act, (from, to));
    plain.retain(|plain| is_right(plain));
    // A blank line can get an indent for what is typed next.
    if !is_blank && !plain.is_empty() && !plain.contains(&after) {
        return problem(&format!("{plain:?} is right too"));
    }
    Ok(after)
}

/// What the text is if an edit writes only what is typed, or takes whole lines. Where that is right, nothing else may
/// be written.
fn plain_edits(text: &str, before: &Field, act: Act, (from, to): (At, At)) -> Vec<String> {
    let new = act.new_code();
    if new.contains('\n') {
        return Vec::new();
    }
    let mut plain = vec![[&text[..from.0], new, &text[to.0..]].concat()];
    let starts_line =
        |at: At| before.code[..at.1].is_empty() || before.code[..at.1].ends_with('\n');
    if new.is_empty() && starts_line(from) && starts_line(to) {
        plain.push(
            [
                &text[..line_start(text, from.0)],
                &text[line_start(text, to.0)..],
            ]
            .concat(),
        );
    }
    plain
}

/// Whether an edit of `range`, which changed the bytes in `made`, only changed that and the start of its first line.
fn keeps_the_rest(text: &str, act: Act, range: ByteRange, made: ByteRange, after: &str) -> bool {
    let (start, mut end) = (range.start as usize, range.end as usize);
    let line = line_start(text, start);
    if start == end && start == line {
        // A blank line at the end of open code can have a part of its start outside of the code.
        end = text.len() - text[end..].trim_start_matches([' ', '\t', '>']).len();
    }
    if (made.start as usize) < line || end < made.end as usize {
        return false;
    }
    let is_word = |c: &char| !c.is_whitespace() && *c != '>';
    let lines = &after[line..after.len() - (text.len() - end)];
    let kept = text[line..start].chars().chain(act.new_code().chars());
    lines.chars().filter(is_word).eq(kept.filter(is_word))
}

fn act() -> impl Strategy<Value = Act> {
    let new = prop::sample::select(vec![
        "b",
        " ",
        "  a",
        "\t",
        "\n",
        "\n  c",
        "x\n\n  y",
        " \nz",
        "é\n",
        "  d\n    e\n f",
    ]);
    prop_oneof![
        3 => new.prop_map(Act::Put),
        2 => Just(Act::Delete),
        1 => Just(Act::Enter),
    ]
}

/// The lines of the code: the places where each one starts and ends, and whether it has text.
fn lines_of(field: &Field) -> Vec<(At, At, bool)> {
    let is_end = |place: &At| matches!(field.code.as_bytes().get(place.1), None | Some(b'\n'));
    let mut from = None;
    let mut lines = Vec::new();
    for &place in &field.places {
        let start: At = *from.get_or_insert(place);
        if is_end(&place) {
            let has_text = !field.code[start.1..place.1].trim().is_empty();
            lines.push((start, place, has_text));
            from = None;
        }
    }
    lines
}

/// Deletes from the start of a line of the code to the end of that or one below, or to the start of it, and types a
/// letter there.
fn type_again(text: &str, pick: usize, count: usize, is_to_start: bool) -> Result<(), String> {
    let Some(before) = Field::of(text) else {
        return Ok(());
    };
    let lines = lines_of(&before);
    let number = pick % lines.len();
    let last = number + count % (lines.len() - number);
    let (start, end, _) = lines[last];
    let (from, to) = (lines[number].0, if is_to_start { start } else { end });
    if from == to {
        return Ok(());
    }
    let ending = dominant(text);
    let old = split(text);
    let at = Spot::find(text, ending, &old, from.0 as u32).ok_or("no block")?;
    let edited = delete(
        at,
        ByteRange::new(from.0 as u32, to.0 as u32),
        &Kept::default(),
    );
    let blank = edited.made.apply(text).ok_or("the range does not fit")?;
    let (new, caret) = (split(&blank), edited.caret);
    let typed = match Spot::find(&blank, ending, &new, caret) {
        Some(at) => insert(at, ByteRange::new(caret, caret), "b", &edited.kept),
        None => insert_on_row(&blank, ending, &new, caret, "b", &edited.kept),
    };
    let after = typed
        .ok_or("no edit")?
        .made
        .apply(&blank)
        .ok_or("the range does not fit")?;
    let problem = |what: &str| Err(format!("{what}: {blank:?}, then {after:?}"));
    // Behind the letter, a tab that was partly indent is all code, unless the line was blank and has spaces for it.
    let wanted = before.read_with(from.1, to.1, "b");
    let without_blanks = |code: &str| -> Vec<String> {
        let line = |line: &str| line.trim_end().to_owned();
        code.split('\n').map(line).collect()
    };
    if Field::of(&after)
        .is_none_or(|field| without_blanks(&field.read()) != without_blanks(&wanted))
        || read(&after).0 != read(text).0
    {
        return problem(&format!("line {number} is not typed in the code"));
    }
    let start = line_start(text, from.0);
    let end = line_end(text, to.0);
    if !after.starts_with(&text[..start]) || !after[start..].ends_with(&text[end..]) {
        return problem("other lines are changed");
    }
    let line = &after[start..after.len() - (text.len() - end)];
    if line.contains(['\r', '\n']) {
        return problem("there is a line more");
    }
    Ok(())
}

/// Deletes from the paragraph above the code to the start of one of its lines.
fn delete_from_above(text: &str, is_all: bool, pick: usize) -> Result<(), String> {
    let Some(before) = Field::of(text) else {
        return Ok(());
    };
    let mut lines = lines_of(&before);
    lines.retain(|line| line.2);
    if lines.is_empty() {
        return Ok(());
    }
    let to = lines[pick % lines.len()].0;
    let above = text.find('p').ok_or("no text above")? + usize::from(!is_all);
    let range = ByteRange::new(above as u32, to.0 as u32);
    let edited = delete_between(text, dominant(text), &split(text), range).ok_or("no edit")?;
    let after = edited.made.apply(text).ok_or("the range does not fit")?;
    let problem = |what: &str| Err(format!("{what}: {after:?}"));
    let wanted = before.read_with(0, to.1, "");
    let field = Field::of(&after).ok_or_else(|| format!("no code in {after:?}"))?;
    if field.read() != wanted || !is_code(&read(&after).1, &wanted, before.is_closed) {
        return problem(&format!("not the code {wanted:?}"));
    }
    if !after.ends_with(&text[line_end(text, to.0)..]) {
        return problem("the lines below are changed");
    }
    // If the line is right as it was, it has to be so, or have the start of the first line of the code. With more
    // spaces before a `>`, it could go on with an item above.
    let (start, end) = (line_start(text, to.0), line_end(text, to.0));
    let first = before.places[0].0;
    let spliced = [&text[line_start(text, first)..first], &text[to.0..end]].concat();
    let at = field.places[0].0;
    let line = &after[line_start(&after, at)..line_end(&after, at)];
    let same = [
        &after[..line_start(&after, at)],
        &text[start..end],
        &after[line_end(&after, at)..],
    ]
    .concat();
    let is_further_in = text[start..end].contains("  >");
    if same != after && line != spliced && !is_further_in && read(&same) == read(&after) {
        return problem(&format!("{same:?} is right too"));
    }
    Ok(())
}

/// Types on the closing fence, or deletes a part of it. The caret can be there right after it was typed.
fn edit_closing_fence(text: &str, marks: &str, from: usize, to: usize) -> Result<(), String> {
    let split = split(text);
    let mut pieces = split.pieces.iter().enumerate();
    let (piece, code) = pieces
        .find(|(_, piece)| is_code_piece(piece))
        .ok_or("no code")?;
    let content = code.content.end as usize;
    let fence = content + text[content..].find(marks).ok_or("no closing fence")?;
    // Before the marks is the place of code without a line.
    let place = |at: usize| (fence + 1 + at % marks.len()) as u32;
    let range = ByteRange::new(place(from).min(place(to)), place(from).max(place(to)));
    let at = Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece,
    };
    let (edited, new) = if range.start == range.end {
        (insert(at, range, "x", &Kept::default()), "x")
    } else {
        (Some(delete(at, range, &Kept::default())), "")
    };
    let after = edited.ok_or("no edit")?.made.apply(text);
    let plain = [
        &text[..range.start as usize],
        new,
        &text[range.end as usize..],
    ];
    match after {
        Some(after) if after == plain.concat() => Ok(()),
        after => Err(format!("{range:?} gives {after:?}")),
    }
}

/// Joins the two lines where long code is cut into pieces.
fn join_pieces(text: &str) -> Result<(), String> {
    let split = split(text);
    let pieces = split.pieces.iter().enumerate();
    let mut pieces = pieces.filter(|(_, piece)| is_code_piece(piece));
    let (Some((above, _)), Some((below, piece))) = (pieces.next(), pieces.next()) else {
        return Ok(());
    };
    let before = Field::of(text).ok_or("no code")?;
    let cut = piece.content.start as usize;
    let index = before
        .places
        .iter()
        .position(|place| place.0 >= cut)
        .ok_or("no line")?;
    let range = (before.places[index - 1], before.places[index]);
    let at = |piece| Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece,
    };
    for edited in [
        backspace_at_start(at(below), None),
        delete_at_end(at(above), None),
    ] {
        check(text, &before, Act::Delete, range, &edited.ok_or("no edit")?)?;
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn an_edit_of_code_changes_only_that_code(
        document in document(),
        acts in prop::collection::vec((act(), 0..1000_usize, 0..1000_usize), 1..5),
    ) {
        let first = document.text();
        let mut text = first.clone();
        let mut changes = Vec::new();
        for (act, from, to) in acts {
            let before = text.clone();
            match make(&mut text, act, from, to) {
                Ok(change) => changes.extend(change),
                Err(problem) => prop_assert!(false, "{act:?} in {before:?}: {problem}"),
            }
        }
        for change in changes.iter().rev() {
            prop_assert!(change.revert(&mut text));
        }
        prop_assert_eq!(text, first);
    }

    #[test]
    fn a_line_typed_again_is_the_same_line(
        document in prop_oneof![document(), indented()],
        pick in 0..100_usize,
        count in 0..100_usize,
        is_to_start in any::<bool>(),
    ) {
        let text = document.text();
        let made = type_again(&text, pick, count, is_to_start);
        prop_assert!(made.is_ok(), "{text:?}, {pick}, {count}, {is_to_start}: {made:?}");
    }

    #[test]
    fn an_edit_of_the_closing_fence_changes_only_that(
        document in document(),
        from in 0..5_usize,
        to in 0..5_usize,
    ) {
        if let (Some(marks), true) = (document.fence, document.is_closed) {
            let text = document.text();
            let made = edit_closing_fence(&text, marks, from, to);
            prop_assert!(made.is_ok(), "{text:?}: {made:?}");
        }
    }

    #[test]
    fn a_deletion_from_above_keeps_the_lines_of_code(
        mut document in prop_oneof![document(), indented()],
        is_all in any::<bool>(),
        pick in 0..100_usize,
    ) {
        document.has_above = true;
        if is_all && document.fence.is_some() {
            document.can_be_behind_marker(pick);
        } else if is_all {
            // Of a wide gap before code by indent, all but one space becomes code (known issue 41).
            document.around.retain(|around| !matches!(around, Around::Item("-   ")));
        }
        let text = document.text();
        let made = delete_from_above(&text, is_all, pick);
        prop_assert!(made.is_ok(), "{text:?}, {is_all}: {made:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn long_code_is_joined_where_it_is_cut(
        mut document in prop_oneof![document(), indented()],
        above in PIECE_LINES - 4..=PIECE_LINES,
    ) {
        let filler = vec![("x", 0); above];
        document.code.splice(..0, filler);
        let text = document.text();
        let made = join_pieces(&text);
        prop_assert!(made.is_ok(), "{text:?}: {made:?}");
    }
}
