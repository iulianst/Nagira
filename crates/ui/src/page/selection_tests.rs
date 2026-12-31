//! Edit mode with random selections over blocks, and what a person does with them.

use nagira_core::ByteRange;
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::{Piece, PieceKind, split};
use proptest::prelude::*;
use rune::{Key, Runtime};

use super::Where;
use super::input::tests::{editing, files, save};
use super::mouse::tests::selected;
use super::selected::Selected;
use super::tests::{assert_focused, open_at, page, text};
use super::whole_tests::{check, steps};
use crate::State;
use crate::document::undo::Way;
use crate::documents::{nested, nested_with};

mod acts;
#[path = "../../../markdown/tests/common/bare.rs"]
mod bare;
#[path = "../../../markdown/tests/common/cuts.rs"]
mod cuts;
#[path = "../../../markdown/tests/common/math.rs"]
pub(super) mod math;
#[path = "../../../markdown/tests/common/shown.rs"]
mod reading;

use acts::{Act, Reach, act, command, go, reach};
use cuts::{NONE, plain, wrong_around};
use math::with_math;

/// The document with what is selected, and what the caret is in.
fn place(rt: &Runtime<State>) -> (String, Where) {
    (selected(rt), page(rt).active.place)
}

fn check_place(rt: &Runtime<State>, what: &str) -> Result<(), TestCaseError> {
    check(rt)?;
    let ends = page(rt).ends();
    for at in [ends.anchor as usize, ends.caret as usize] {
        prop_assert!(text(rt).is_char_boundary(at));
        prop_assert!(!is_inside_crlf(text(rt), at));
    }
    assert_focused(rt, what);
    Ok(())
}

/// The page before something is done.
struct Before {
    text: String,
    place: (String, Where),
    range: ByteRange,
    /// The drawn block with the caret.
    on_block: Option<ByteRange>,
    is_across: bool,
    kind: Option<PieceKind>,
    /// What the block is that the selection starts in.
    first: Option<PieceKind>,
    /// Whether the text typed next takes out a blank line above it, which an edit put there.
    has_blank: bool,
}

impl Before {
    fn new(rt: &Runtime<State>) -> Self {
        let page = page(rt);
        let range = page.ends().range();
        let first = page
            .split
            .pieces
            .iter()
            .find(|piece| range.start < piece.range.end);
        Self {
            text: text(rt).to_owned(),
            place: place(rt),
            range,
            on_block: page.own_bounds(text(rt)),
            is_across: page.selected.is_some(),
            kind: kind(rt),
            first: first.map(|piece| piece.kind),
            has_blank: page.kept.blank.is_some(),
        }
    }

    /// Checks the text after `act`: what was not selected is still there, and nothing else is.
    fn check(&self, rt: &Runtime<State>, act: &Act) -> Result<(), TestCaseError> {
        let after = text(rt);
        let letters = |text: &str, range| reading::letters(text, &split(text), range);
        let selected = letters(&self.text, self.range);
        let all = |text: &str| letters(text, ByteRange::new(0, text.len() as u32));
        if act.is_format() {
            prop_assert_eq!(all(&self.text), all(after));
        }
        if act.keeps() {
            // Known issue 37: Tab in one block of code is for the line with the caret.
            let is_line =
                act.is_tab() && !self.is_across && matches!(self.kind, Some(PieceKind::Code(_)));
            if !self.range.is_empty() && !is_line {
                prop_assert_eq!(selected, letters(after, page(rt).ends().range()));
            }
            return Ok(());
        }
        // The tests of the commands themselves check what they may change.
        if matches!(act, Act::Run(_)) || self.is_known(rt, act, selected.is_empty()) {
            return Ok(());
        }
        let before = split(&self.text);
        // A drawn block is cut whole, and text is written below it.
        let range = match (self.on_block, act) {
            (Some(block), Act::Cut) => block,
            (Some(block), _) => ByteRange::new(block.end, block.end),
            _ => self.range,
        };
        let wrong = wrong_around(&self.text, &before, range, act.new_text(), after);
        prop_assert_eq!(wrong, None);
        Ok(())
    }

    /// Whether `act` does something else than to replace the selection, or a known issue. `is_empty` says that no
    /// letter is selected.
    fn is_known(&self, rt: &Runtime<State>, act: &Act, is_empty: bool) -> bool {
        let is_language = |place| matches!(place, Where::Language(_));
        if is_language(self.place.1) || is_language(page(rt).active.place) {
            return true;
        }
        let is_same = self.text == text(rt);
        // A marker without a space after it is only one while nothing follows.
        let ends_bare = |kind: Option<PieceKind>, above: &str| match kind {
            Some(PieceKind::Empty) => !above.ends_with([' ', '\t', '\r', '\n']),
            Some(PieceKind::Heading(_)) => above.ends_with('#'),
            _ => false,
        };
        let (above, below) = text(rt).split_at(page(rt).caret() as usize);
        let becomes_marker = ends_bare(kind(rt), above) || is_marker_alone(above, below);
        match act {
            // Beside hidden marks nothing that shows is selected, and the letter there goes.
            Act::Press(Key::Delete | Key::Backspace, _) => {
                becomes_marker || !self.is_across && is_empty
            }
            Act::Cut => becomes_marker,
            // The line of a heading or of code cannot break.
            Act::Press(Key::Enter, true) => is_same,
            // Known issue 32: the rest of an item goes out of it while its first text is empty. HTML that is none any more
            // is in the paragraph above it, which Enter splits there.
            // Known issue 90: text like a marker is one at the start of the new paragraph.
            Act::Press(Key::Enter, false) => {
                let below = &self.text[self.range.end as usize..];
                let word = below.split([' ', '\t', '\r', '\n']).next();
                let is_like_marker =
                    |word| is_marker_alone(word, "") || word.starts_with(['#', '>']);
                word.is_some_and(is_like_marker)
                    || self.has_blank
                    || kind(rt) == Some(PieceKind::Empty)
                    || self.first == Some(PieceKind::Html)
            }
            // A field gives its own selection back when the composition over it is cancelled.
            Act::Compose(false) => !self.is_across && is_same,
            _ => {
                let above = &self.text[..self.range.start as usize];
                let is_marker = is_empty && ends_bare(self.kind, above);
                // Known issue 38: only the first pasted line stays in a heading, but not what ends its text.
                let is_heading = |piece: &Piece| {
                    let is_touched =
                        piece.range.start <= self.range.end && self.range.start < piece.range.end;
                    is_touched && matches!(piece.kind, PieceKind::Heading(_))
                };
                let has_lines = act.new_text().contains('\n');
                // Known issue 39: a line break pasted right before marks that end keeps them from it.
                let below = &text(rt)[page(rt).caret() as usize..];
                let has_break = act.new_text().ends_with('\n');
                let is_before_marks = has_break && below.starts_with(['*', '~', '_']);
                // Known issue 42: one pasted above an indented line of a paragraph makes code of that.
                let next = below.trim_start_matches(['\r', '\n']);
                let is_before_indent =
                    has_break && (next.starts_with("    ") || next.starts_with('\t'));
                // Known issue 40: text in place of the end of code by indent, from an empty line, is not code.
                let is_empty_line = above.is_empty() || above.ends_with(['\r', '\n']);
                let is_end_of_code =
                    self.is_across && is_empty_line && self.first == Some(PieceKind::Code(None));
                self.has_blank
                    || is_marker
                    || is_end_of_code
                    || is_before_marks
                    || is_before_indent
                    || has_lines && split(&self.text).pieces.iter().any(is_heading)
            }
        }
    }
}

/// Whether the line with the caret, which is between the texts, is only a marker. Text below can be in its item.
fn is_marker_alone(above: &str, below: &str) -> bool {
    let line = above.rsplit(['\r', '\n']).next().unwrap_or_default();
    let line = line.trim_start_matches([' ', '\t', '>']);
    let sign = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_end = below.is_empty() || below.starts_with(['\r', '\n']);
    is_end && ["-", "+", "*", ".", ")"].contains(&sign)
}

/// What the block with the caret is.
fn kind(rt: &Runtime<State>) -> Option<PieceKind> {
    let page = page(rt);
    let piece = page.active.place.field_piece()?;
    Some(page.split.pieces[piece].kind)
}

/// Makes `act`, and checks what it did to the document and that it can be undone. It is, unless it `stays`: more
/// is left to select then.
fn make_and_check(rt: &mut Runtime<State>, act: &Act, stays: bool) -> Result<(), TestCaseError> {
    if page(rt).is_formula_open() {
        // Its TeX has tests of its own. Blanks can wait in it, so that one undo does not take all back.
        act.make(rt);
        return Ok(());
    }
    rt.state.doc.as_mut().expect("the document").end_run();
    let (before, count) = (Before::new(rt), steps(rt, Way::Undo));
    act.make(rt);
    let what = format!("{act:?} in {:?}", before.place.0);
    check_place(rt, &what)?;
    if matches!(act, Act::Go(_)) {
        return Ok(());
    }
    before.check(rt, act)?;
    if steps(rt, Way::Undo) == count {
        prop_assert_eq!(text(rt), before.text, "not recorded");
        return Ok(());
    }
    prop_assert_eq!(steps(rt, Way::Undo), count + 1, "one step");
    let after = place(rt);
    if page(rt).has_open_row() {
        go(rt, Way::Undo);
    }
    go(rt, Way::Undo);
    prop_assert_eq!(&place(rt), &before.place, "undone");
    check_place(rt, &what)?;
    go(rt, Way::Redo);
    prop_assert_eq!(&place(rt), &after, "made again");
    check_place(rt, &what)?;
    if !stays {
        go(rt, Way::Undo);
    }
    Ok(())
}

/// Any documents, and more of those that all checks are made for, also with several line endings in one. A third has
/// formulas in place of code.
fn source() -> impl Strategy<Value = String> {
    let endings = prop::collection::vec(prop::sample::select(vec!["\n", "\r\n", "\r"]), 1..6);
    let checked = || nested_with(NONE).prop_map(|text| without_odd(&plain(&text)));
    let source = prop_oneof![
        3 => checked(),
        2 => nested(),
        2 => (checked(), endings).prop_map(|(text, endings)| with_endings(&text, &endings)),
    ];
    (source, prop::bool::weighted(0.33)).prop_map(
        |(text, has_math)| {
            if has_math { with_math(&text) } else { text }
        },
    )
}

/// `text` with something like it in place of most of what the check of the letters leaves out.
fn without_odd(text: &str) -> String {
    let text = text.replace("]: ", "] ").replace("===", "---");
    let text = text.replace("```>", "```").replace("~~~ b", "~~~");
    text.replace("~~~ rs", "~~~").replace(['<', '|'], "")
}

/// `text` with these line endings, one after the other.
fn with_endings(text: &str, endings: &[&str]) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut endings = endings.iter().cycle();
    let lines = text.split_inclusive('\n').map(|line| {
        let ending = endings.next().copied().unwrap_or_default();
        line.replace('\n', ending)
    });
    lines.collect()
}

/// Selects and acts, one after the other, with all the checks.
fn run(rt: &mut Runtime<State>, acts: Vec<(Reach, Act, bool)>) -> Result<(), TestCaseError> {
    for (reach, act, stays) in acts {
        reach.clone().select(rt);
        let before = selected(rt);
        check_place(rt, &format!("{reach:?}"))
            .and_then(|()| make_and_check(rt, &act, stays))
            .map_err(|problem| {
                TestCaseError::fail(format!("{reach:?} {act:?} in {before:?}: {problem}"))
            })?;
    }
    Ok(())
}

fn undo_all(rt: &mut Runtime<State>) {
    while steps(rt, Way::Undo) > 0 {
        go(rt, Way::Undo);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn what_is_done_with_a_selection_changes_nothing_else(
        source in source(),
        acts in prop::collection::vec((reach(), act(), any::<bool>()), 12),
    ) {
        let mut rt = open_at(&source, 0);
        run(&mut rt, acts)?;
        undo_all(&mut rt);
        prop_assert_eq!(text(&rt), source);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn commands_and_edits_go_with_each_other(
        source in source(),
        acts in prop::collection::vec(
            (reach(), prop_oneof![3 => command(), 1 => act()], any::<bool>()),
            12,
        ),
    ) {
        let mut rt = open_at(&source, 0);
        run(&mut rt, acts)?;
        undo_all(&mut rt);
        prop_assert_eq!(text(&rt), source);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10))]

    #[test]
    fn a_file_has_what_the_page_has_and_gets_its_bytes_back(
        source in source(),
        has_bom in any::<bool>(),
        acts in prop::collection::vec((reach(), act(), any::<bool>()), 4),
    ) {
        let bom = if has_bom { "\u{feff}" } else { "" };
        let bytes = format!("{bom}{source}");
        let (file, _) = files("selections", bytes.as_bytes());
        let mut rt = editing(&file);
        prop_assert_eq!(text(&rt), &source);
        run(&mut rt, acts)?;
        save(&mut rt);
        let written = std::fs::read_to_string(&file).expect("the file reads");
        prop_assert_eq!(written, format!("{bom}{}", text(&rt)));
        undo_all(&mut rt);
        save(&mut rt);
        prop_assert_eq!(std::fs::read_to_string(&file).expect("the file reads"), bytes);
        let _ = std::fs::remove_dir_all(file.parent().expect("a folder"));
    }
}

#[test]
fn a_change_of_mode_does_not_select_a_block_that_the_selection_only_touches() {
    for (source, from, to) in [
        ("~~~\na\n~~~\n", 9, 10),
        ("a\n\n***\n", 6, 7),
        ("a\n\n***\n\nb\n", 6, 9),
        ("a\n\n***\n\nb\n", 1, 3),
        ("a\n\n***\n\nb\n", 1, 6),
    ] {
        for (anchor, caret) in [(from, to), (to, from)] {
            let mut rt = open_at(source, 0);
            rt.update(move |s: &mut State, _| {
                s.on_page(|page, doc| {
                    page.select(doc.text(), Selected { anchor, caret });
                    page.settle(doc.text());
                    page.take_focus();
                });
            });
            let before = page(&rt).ends().range();
            Act::ChangeMode.make(&mut rt);
            assert_eq!(
                page(&rt).ends().range(),
                before,
                "{source:?} {anchor} {caret}"
            );
        }
    }
}

#[test]
fn a_selection_closes_the_open_formula() {
    let source = "a $x$ b";
    let mut rt = open_at(source, 5);
    let select = |rt: &mut Runtime<State>, anchor, caret| {
        rt.update(move |s: &mut State, _| {
            s.on_page(|page, doc| page.select(doc.text(), Selected { anchor, caret }));
        });
    };
    select(&mut rt, 2, 5);
    Act::Press(Key::Enter, false).make(&mut rt);
    assert!(page(&rt).is_formula_open());
    select(&mut rt, 7, 7);
    assert!(!page(&rt).is_formula_open());
    Act::Press(Key::Backspace, false).make(&mut rt);
    assert_eq!(text(&rt), "a $x$ ");
}
