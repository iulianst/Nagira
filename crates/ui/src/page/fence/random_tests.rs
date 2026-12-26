//! Random keys, clicks, pastes, compositions and undos, with a plain model beside them that says from what was done
//! whether the fence on the line with the caret was just typed. Enter adds an end exactly when it was.

use std::collections::HashMap;

use nagira_core::ByteRange;
use nagira_core::history::StepKind;
use nagira_markdown::edit::{Spot, end_code};
use proptest::prelude::*;
use rune::{Ime, Key, Mods, Runtime};

use crate::State;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::page::Where;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{click_at, open_at, page, text};
use crate::tests::helpers::{centre, primary, settle};

/// Something a person does.
#[derive(Clone, Debug)]
enum Act {
    /// Each character is a key.
    Type(String),
    Paste(&'static str),
    Compose(&'static str),
    Press(Key, bool),
    /// Undo, redo or select all.
    Shortcut(char),
    Click(f32, f32),
    /// A click on one of the closed tags in view.
    Tag(usize),
    Name(&'static str),
}

impl Act {
    /// How many of the marks at the start of the line with the caret were there before this wrote its own. `None` if it
    /// wrote none.
    fn marks_left(&self, after: &Look) -> Option<usize> {
        let text = match self {
            Self::Type(text) => text.as_str(),
            Self::Paste(text) | Self::Compose(text) => text,
            _ => return None,
        };
        if !text.contains(['`', '~']) {
            return None;
        }
        let line = line(&after.text, after.caret);
        let own = &after.text[line.clone()];
        let at = own.find(['`', '~'])?;
        let len = own[at..].len() - own[at..].trim_start_matches(&own[at..=at]).len();
        let first = line.start + at;
        // The caret is behind what was written.
        let written = after.caret.saturating_sub(text.len())..after.caret;
        Some(
            (first..first + len)
                .filter(|at| !written.contains(at))
                .count(),
        )
    }
}

fn act() -> impl Strategy<Value = Act> {
    let of = |all: &[&'static str]| prop::sample::select(all.to_vec());
    let typed = [
        "`", "`", "```", "~", "~~~", "```js", "a", "é", " ", "`a`", "- ", "> ",
    ];
    let pasted = [
        "`", "```", "```js", "~~~~", "a", "a\n```", "```\n", "```\na",
    ];
    let keys = [
        Key::Enter,
        Key::Enter,
        Key::Enter,
        Key::Backspace,
        Key::Backspace,
        Key::Delete,
        Key::Tab,
        Key::Escape,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
    ];
    prop_oneof![
        8 => of(&typed).prop_map(|text| Act::Type(text.to_owned())),
        2 => of(&pasted).prop_map(Act::Paste),
        1 => of(&["`", "```", "日"]).prop_map(Act::Compose),
        12 => (prop::sample::select(keys.to_vec()), prop::bool::weighted(0.2))
            .prop_map(|(key, shift)| Act::Press(key, shift)),
        2 => prop::sample::select(vec!['z', 'z', 'y', 'a']).prop_map(Act::Shortcut),
        2 => (290.0_f32..500.0, 90.0_f32..500.0).prop_map(|(x, y)| Act::Click(x, y)),
        1 => (0..4_usize).prop_map(Act::Tag),
        1 => of(&["js", "日本", ""]).prop_map(Act::Name),
    ]
}

/// Documents with open and closed code, and lines that are nearly a fence.
fn document() -> impl Strategy<Value = String> {
    let lines = [
        "",
        "",
        "",
        "a",
        "b",
        "```",
        "```",
        "```js",
        "``",
        "```b`",
        "~~~",
        "~~",
        "- ",
        "- a",
        "- ```",
        "  ```",
        "  a",
        "> ",
        "> ```",
        "> a",
        "- [ ] a",
        "# h",
        "---",
        "```日本",
    ];
    let line = prop::sample::select(lines.to_vec());
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    (prop::collection::vec(line, 0..8), ending).prop_map(|(lines, ending)| lines.join(ending))
}

/// What is known of the line with the caret since the caret came there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Seen {
    NoFence,
    Typed,
    Old,
    /// The model cannot say.
    Unknown,
}

/// The page as a person sees it.
struct Look {
    text: String,
    caret: usize,
    selected: ByteRange,
    is_on_fence: bool,
    /// Whether the selection starts on the line of a fence.
    is_from_fence: bool,
    /// Whether the caret is in a row that is not in the document yet, or below a block.
    is_on_row: bool,
}

impl Look {
    fn at(rt: &Runtime<State>) -> Self {
        let (page, text) = (page(rt), text(rt).to_owned());
        let selected = page.ends().range();
        // In one block, the page takes the end of what is selected for the caret. So it does not leave the line when it
        // goes up with Shift and comes back.
        let caret = page
            .selected
            .map_or(selected.end, |selected| selected.caret) as usize;
        let place = page.active.place;
        let is_on_row = matches!(place, Where::New(_) | Where::End | Where::Below(_));
        let is_fence = |at: usize| {
            let line = line(&text, at);
            page.split.pieces.iter().any(|piece| {
                let language = piece.language(&text);
                language.is_some_and(|at| {
                    line.start <= at.start as usize && at.start as usize <= line.end
                })
            })
        };
        Self {
            caret,
            selected,
            is_on_fence: !is_on_row && is_fence(caret),
            is_from_fence: is_fence(selected.start as usize),
            is_on_row,
            text,
        }
    }

    fn line(&self) -> &str {
        &self.text[line(&self.text, self.caret)]
    }

    fn has_marks(&self) -> bool {
        self.line().contains(['`', '~'])
    }

    fn line_number(&self) -> usize {
        self.text[..self.caret]
            .replace("\r\n", "\n")
            .matches(['\r', '\n'])
            .count()
    }

    fn has_lines_selected(&self) -> bool {
        let ByteRange { start, end } = self.selected;
        self.text[start as usize..end as usize].contains(['\r', '\n'])
    }

    /// What a caret finds that comes to the line.
    fn arrival(&self) -> Seen {
        if self.is_on_fence {
            Seen::Old
        } else {
            Seen::NoFence
        }
    }
}

fn line(text: &str, at: usize) -> std::ops::Range<usize> {
    let start = text[..at].rfind(['\r', '\n']).map_or(0, |found| found + 1);
    let end = text[at..]
        .find(['\r', '\n'])
        .map_or(text.len(), |found| at + found);
    start..end
}

struct Model {
    seen: Seen,
    /// Whether an old fence was damaged. Known issue 96: one that is typed there again can count as new, so from then on
    /// the model says nothing about a fence that it takes for a typed one.
    was_damaged: bool,
    /// What was known at each place, for the undos.
    places: HashMap<(String, usize), Seen>,
}

impl Model {
    fn new(look: &Look) -> Self {
        let mut model = Self {
            seen: look.arrival(),
            was_damaged: false,
            places: HashMap::new(),
        };
        model.note(look);
        model
    }

    fn note(&mut self, look: &Look) {
        self.places
            .insert((look.text.clone(), look.caret), self.seen);
    }

    fn follow(&mut self, before: &Look, act: &Act, after: &Look, undone: Option<StepKind>) {
        let is_same_line =
            before.line_number() == after.line_number() && before.is_on_row == after.is_on_row;
        // Over a selection that has the same text in it, the field only shows that the rest of it went.
        let is_cut = matches!(act, Act::Type(_) | Act::Compose(_))
            && !before.selected.is_empty()
            && is_cut(&before.text, &after.text);
        let is_typed = match act {
            Act::Type(_) | Act::Compose(_) => !is_cut,
            Act::Paste(text) => !text.contains('\n'),
            _ => false,
        };
        let breaks = |look: &Look| look.text.matches(['\r', '\n']).count();
        let has_new_line = breaks(before) < breaks(after);
        let seen = match act {
            Act::Shortcut('z' | 'y') if before.text != after.text => {
                let place = (after.text.clone(), after.caret);
                let seen = self.places.get(&place).copied();
                match seen.unwrap_or(Seen::Unknown) {
                    // Only the undo of an Enter leaves a fence new.
                    Seen::Typed if undone != Some(StepKind::LineBreak) => after.arrival(),
                    seen => seen,
                }
            }
            Act::Name(_) => self.seen,
            // Of several blocks it is deleted first, and the text is typed then. On a line the page takes a fence for an
            // old one or keeps what it knows.
            _ if is_cut && (before.has_lines_selected() || self.seen != Seen::Old) => Seen::Unknown,
            _ if before.has_lines_selected() && before.text != after.text => {
                let left = act.marks_left(after).filter(|_| is_typed);
                if left == Some(0) && before.is_from_fence {
                    // It is new, but the page can take it for what is left of the old one, which is the safe side.
                    Seen::Unknown
                } else if left == Some(0) {
                    Seen::NoFence
                } else if is_typed && !before.is_from_fence || left.is_some_and(|left| left < 3) {
                    // The marks left are of text, and the typed ones made a fence of it.
                    Seen::Unknown
                } else {
                    // Marks are left of an old fence.
                    after.arrival()
                }
            }
            // These end a selection in the block that the caret was in before, and the page does not know the line then. It
            // takes a fence that the next edit completes for an old one, which is the safe side.
            Act::Press(Key::Escape | Key::Home | Key::End, _)
                if before.has_lines_selected() && !after.is_on_fence =>
            {
                Seen::Unknown
            }
            // What is left of an old fence can go to another line, as with an Enter before it.
            _ if self.seen == Seen::Old
                && !is_typed
                && before.text != after.text
                && after.has_marks() =>
            {
                Seen::Old
            }
            // From an empty item above code, the text goes to the line of the item, or to a new one.
            _ if is_typed && (before.is_on_row || !is_same_line || has_new_line) => Seen::NoFence,
            _ if is_typed => self.seen,
            // An empty line goes, and the caret is on the next.
            Act::Press(Key::Delete, _) if before.line().trim().is_empty() => after.arrival(),
            Act::Press(Key::Delete, _) if !is_same_line => after.arrival(),
            Act::Press(Key::Delete | Key::Tab, _) => self.seen,
            // Enter in an empty item takes the line out of the item.
            Act::Press(Key::Enter, _) if is_same_line && before.selected.is_empty() => self.seen,
            Act::Press(Key::Enter, _) | Act::Paste(_) if before.text != after.text => {
                after.arrival()
            }
            _ if is_same_line => self.seen,
            _ => after.arrival(),
        };
        self.was_damaged |=
            self.seen == Seen::Old && before.text != after.text && !after.is_on_fence;
        self.seen = match seen {
            Seen::Typed if !after.has_marks() => Seen::NoFence,
            Seen::Typed if self.was_damaged => Seen::Unknown,
            Seen::NoFence if after.is_on_fence && is_typed && self.was_damaged => Seen::Unknown,
            Seen::NoFence if after.is_on_fence && is_typed => Seen::Typed,
            Seen::NoFence if after.is_on_fence => Seen::Old,
            seen => seen,
        };
        self.note(after);
    }
}

/// Whether `after` is `before` without a part of it.
fn is_cut(before: &str, after: &str) -> bool {
    let same = before.bytes().zip(after.bytes());
    let start = same.take_while(|(a, b)| a == b).count();
    let same = before.bytes().rev().zip(after.bytes().rev());
    let end = same.take_while(|(a, b)| a == b).count();
    after.len() <= before.len() && start + end >= after.len()
}

/// The marks of all fences.
fn marks(text: &str) -> usize {
    text.matches("```").count() + text.matches("~~~").count()
}

/// Does the act. Typed text is one act for each character.
fn act_on(rt: &mut Runtime<State>, act: &Act) {
    match act {
        Act::Type(text) => press(rt, Key::Text(text.clone())),
        Act::Paste(text) => {
            rt.paste(*text);
        }
        Act::Compose(text) => {
            let end = text.len();
            rt.ime(Ime::Preedit((*text).into(), Some((end, end)), Vec::new()));
            settle(rt);
            rt.ime(Ime::Commit((*text).into()));
        }
        Act::Press(key, false) => press_with(rt, key.clone(), Mods::default()),
        Act::Press(key, true) => press_with(rt, key.clone(), shift()),
        Act::Shortcut(letter) => {
            rt.key(primary(*letter));
        }
        Act::Click(x, y) => click_at(rt, *x, *y),
        Act::Tag(of) => {
            let elements = rt.elements();
            let is_tag = |key: &str| key.starts_with("tag-");
            let tags = elements
                .iter()
                .filter(|e| e.key.as_deref().is_some_and(is_tag));
            let tags: Vec<_> = tags.map(|tag| tag.rect).collect();
            if let Some(tag) = tags.get(*of % tags.len().max(1)) {
                let (x, y) = centre(*tag);
                click_at(rt, x, y);
            }
        }
        Act::Name(name) => {
            rt.update(|s, _| {
                s.on_page(|page, doc| {
                    page.recorded(doc, Command::Language.step(), |page, doc| {
                        page.set_language(doc, name)
                    })
                });
            });
        }
    }
    settle(rt);
    // Escape and a click beside the text take the keyboard from the page.
    rt.update(|s, _| {
        s.on_page(|page, _| page.take_focus());
    });
    settle(rt);
}

/// Whether Enter would end the code of a fence that was just typed: not where the line below is its end.
fn has_end_to_add(rt: &Runtime<State>) -> bool {
    let (doc, page) = (rt.state.doc.as_ref().expect("the document"), page(rt));
    let at = Spot::find(doc.text(), doc.ending(), &page.split, page.caret());
    at.and_then(end_code).is_some()
}

/// Does all acts, and looks at each Enter on the line of a fence.
fn check(source: &str, start: usize, acts: &[Act]) -> Result<(), TestCaseError> {
    let caret = (0..=source.len()).filter(|&at| source.is_char_boundary(at));
    let caret = caret.cycle().nth(start).expect("a place");
    let mut rt = open_at(source, caret as u32);
    let mut look = Look::at(&rt);
    let mut model = Model::new(&look);
    let letters = |act: &Act| match act {
        Act::Type(text) => text
            .chars()
            .map(|letter| Act::Type(letter.into()))
            .collect(),
        act => vec![act.clone()],
    };
    for act in acts.iter().flat_map(letters) {
        let doc = rt.state.doc.as_ref().expect("the document");
        let undone = doc.recent(Way::Undo, 1).first().copied();
        let undone = undone.filter(|_| matches!(act, Act::Shortcut('z')));
        let is_enter = matches!(act, Act::Press(Key::Enter, _));
        let is_asked =
            is_enter && look.is_on_fence && look.selected.is_empty() && model.seen != Seen::Unknown;
        let is_new = is_asked && model.seen == Seen::Typed;
        let expected = is_new && has_end_to_add(&rt);
        act_on(&mut rt, &act);
        let after = Look::at(&rt);
        if is_asked {
            let has_end = marks(&after.text) > marks(&look.text);
            prop_assert_eq!(
                has_end,
                expected,
                "{:?} at {} of {:?} gave {:?}",
                model.seen,
                look.caret,
                look.text,
                after.text
            );
        }
        model.follow(&look, &act, &after, undone);
        look = after;
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn enter_adds_an_end_exactly_to_a_fence_that_was_just_typed(
        source in document(),
        start in 0..60_usize,
        acts in prop::collection::vec(act(), 1..24),
    ) {
        check(&source, start, &acts)?;
    }
}
