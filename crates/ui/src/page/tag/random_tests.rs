//! What the keys of the open tag write, for each fence of the corpus and in random documents.

use nagira_core::ByteRange;
use nagira_markdown::language_name;
use proptest::prelude::*;
use rune::{Ime, Key, Runtime};

use super::tests::{click_tag, cut, hit, keys, paste, select_page, undo_all};
use crate::State;
use crate::commands::Command;
use crate::documents::nested;
use crate::page::Where;
use crate::page::commands::tests::run;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{open_at, page, put_caret, text};
use crate::tests::helpers::settle;

/// From how many bytes on a document takes long for each key, without the optimizations of a release.
const LONG: usize = 100_000;

/// Each fence of `source`: the piece that starts with it, and where what follows it is.
fn tags(rt: &Runtime<State>) -> Vec<(usize, ByteRange)> {
    let pieces = page(rt).split.pieces.iter().enumerate();
    let tags = pieces.filter_map(|(piece, own)| Some((piece, own.language(text(rt))?)));
    tags.collect()
}

fn open_tag_of(rt: &mut Runtime<State>, piece: usize) {
    let id = page(rt).ids[piece];
    rt.update(move |s, tx| {
        s.on_page(|page, doc| page.open_tag(doc.text(), id));
        s.reveal_page_caret(tx);
    });
    settle(rt);
}

/// For each fence of `source`: a name typed after its tag is opened changes only the bytes of the old name, and one undo
/// or Escape gives the bytes back. Returns how many fences there are.
fn check_names(source: &str) -> Result<usize, TestCaseError> {
    let mut rt = open_at(source, source.len() as u32);
    let tags = tags(&rt);
    // A long file repeats its blocks.
    let step = if source.len() < LONG {
        1
    } else {
        tags.len() / 4 + 1
    };
    for (piece, range) in tags.iter().step_by(step) {
        let info = &source[range.start as usize..range.end as usize];
        let name = language_name(info).unwrap_or(0..0);
        let start = range.start as usize;
        let (above, below) = (&source[..start + name.start], &source[start + name.end..]);
        let named = format!("{above}zz{below}");
        for is_undone in [true, false] {
            open_tag_of(&mut rt, *piece);
            if source.len() < LONG {
                keys(&mut rt, "zz");
            } else {
                // Each key takes so long that a second one is a step of its own.
                press(&mut rt, Key::Text("zz".into()));
            }
            prop_assert_eq!(text(&rt), &named);
            if is_undone {
                hit(&mut rt, 'z');
            } else {
                press(&mut rt, Key::Escape);
            }
            prop_assert_eq!(text(&rt), source);
        }
    }
    Ok(tags.len())
}

#[test]
fn only_the_name_changes() {
    let mut count = 0;
    for (name, source) in crate::documents::files() {
        let count_of = check_names(&source);
        count += count_of.unwrap_or_else(|wrong| panic!("{name}: {wrong}"));
    }
    assert!(count > 20);
}

/// What a person does in a tag.
#[derive(Clone, Debug)]
enum Act {
    Press(Key, bool),
    Paste(&'static str),
    Compose(&'static str),
    All,
    Cut,
    /// A click on one of the tags.
    Open(usize),
}

fn act() -> impl Strategy<Value = Act> {
    let texts = ["a", "é", "`", "~", " ", "{", "\t", "~~~", "a`b"];
    let pasted = [
        "js\nx",
        "\r\nx",
        "~",
        "`",
        " \r```",
        "js {1}",
        "\u{2028}a",
        "\0",
    ];
    let keys = [
        Key::Backspace,
        Key::Delete,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
    ];
    let of = |all: &[&'static str]| prop::sample::select(all.to_vec());
    prop_oneof![
        6 => of(&texts).prop_map(|text| Act::Press(Key::Text(text.into()), false)),
        6 => (prop::sample::select(keys.to_vec()), any::<bool>())
            .prop_map(|(key, has_shift)| Act::Press(key, has_shift)),
        2 => of(&pasted).prop_map(Act::Paste),
        1 => of(&["`", "~", "日"]).prop_map(Act::Compose),
        1 => Just(Act::All),
        1 => Just(Act::Cut),
    ]
}

/// What a person does to a fence and beside it: deletes its marks and types them again, leaves its line and comes back.
fn marks_act() -> impl Strategy<Value = Act> {
    let key = |key| Just(Act::Press(key, false));
    let far = [Key::Up, Key::Down, Key::Left, Key::End, Key::Enter];
    prop_oneof![
        3 => key(Key::Home),
        6 => key(Key::Backspace),
        2 => key(Key::Delete),
        2 => key(Key::Right),
        4 => key(Key::Text("`".into())),
        2 => key(Key::Text("~".into())),
        3 => key(Key::Escape),
        4 => (prop::sample::select(far.to_vec()), prop::bool::weighted(0.2))
            .prop_map(|(key, has_shift)| Act::Press(key, has_shift)),
        1 => (0..2_usize).prop_map(Act::Open),
        3 => act(),
    ]
}

fn do_act(rt: &mut Runtime<State>, act: &Act) {
    match act {
        Act::Press(key, false) => press(rt, key.clone()),
        Act::Press(key, true) => press_with(rt, key.clone(), shift()),
        Act::Paste(pasted) => paste(rt, pasted),
        Act::Compose(text) => {
            let end = text.len();
            rt.ime(Ime::Preedit((*text).into(), Some((end, end)), Vec::new()));
            settle(rt);
            rt.ime(Ime::Commit((*text).into()));
            settle(rt);
        }
        Act::All => hit(rt, 'a'),
        Act::Cut => cut(rt),
        Act::Open(of) => {
            let tags = tags(rt);
            if let Some((piece, _)) = tags.get(of % tags.len().max(1)) {
                open_tag_of(rt, *piece);
            }
        }
    }
}

/// All that is done in the tag of a fence of the file changes only what follows the fence, and leaves the blocks as they
/// are. Then Escape or the undos give the first text.
fn check_keys(source: &str, of: usize, acts: &[Act], is_undone: bool) -> Result<(), TestCaseError> {
    let mut rt = open_at(source, source.len() as u32);
    let tags = tags(&rt);
    let Some(&(piece, info)) = tags.get(of % tags.len().max(1)) else {
        return Ok(());
    };
    open_tag_of(&mut rt, piece);
    let count = page(&rt).split.pieces.len();
    let above = &source[..info.start as usize];
    let below = &source[info.end as usize..];
    let is_last_line = page(&rt).code_start(source, piece) <= info.end;
    for act in acts {
        // This one takes the fence apart where there is no code.
        if !(is_last_line && matches!(act, Act::Press(Key::Backspace, _))) {
            do_act(&mut rt, act);
        }
        let now = text(&rt);
        prop_assert!(
            now.starts_with(above)
                && now.ends_with(below)
                && now.len() >= above.len() + below.len(),
            "{act:?} gave {now:?}"
        );
        let line = &now[above.len()..now.len() - below.len()];
        prop_assert!(!line.contains(['\r', '\n']), "{act:?} gave {now:?}");
        prop_assert_eq!(
            page(&rt).split.pieces.len(),
            count,
            "{:?} gave {:?}",
            act,
            now
        );
        if page(&rt).active.place != Where::Language(piece) || page(&rt).selected.is_some() {
            undo_all(&mut rt);
            prop_assert_eq!(text(&rt), source);
            return Ok(());
        }
    }
    if is_undone {
        undo_all(&mut rt);
    } else {
        press(&mut rt, Key::Escape);
    }
    prop_assert_eq!(text(&rt), source);
    Ok(())
}

/// What is around the text of the open tag: all before it and all after it.
fn around(rt: &Runtime<State>) -> Option<[String; 2]> {
    let page = page(rt);
    let Where::Language(piece) = page.active.place else {
        return None;
    };
    let text = text(rt);
    let info = page.split.pieces[piece].language(text)?;
    // In an item without text above the code, the caret is not in the tag.
    let is_open = info.start <= page.active.caret;
    is_open.then(|| [&text[..info.start as usize], &text[info.end as usize..]].map(str::to_owned))
}

/// Escape against a plain model: as long as a tag is open and nothing around it changes, Escape gives the document as it
/// was when the tag was opened. One undo takes that back, and Escape does it again.
fn check_escape(source: &str, at: usize, typed: &str, acts: &[Act]) -> Result<(), TestCaseError> {
    let mut rt = open_at(source, at as u32);
    if let Some(&(piece, _)) = tags(&rt).first() {
        open_tag_of(&mut rt, piece);
    }
    let typed = typed
        .chars()
        .map(|key| Act::Press(Key::Text(key.to_string()), false));
    // Without a text where the model cannot say when the tag was opened.
    let mut opened: Option<([String; 2], Option<String>)> = None;
    for act in typed
        .chain(acts.iter().cloned())
        .chain([Act::Press(Key::Escape, false)])
    {
        let now = around(&rt);
        if opened.as_ref().map(|(around, _)| around) != now.as_ref() {
            opened = now.map(|around| (around, Some(text(&rt).to_owned())));
        }
        if !matches!(act, Act::Press(Key::Escape, _)) {
            let before = page(&rt).selected.map(|_| text(&rt).to_owned());
            do_act(&mut rt, &act);
            if before.is_some_and(|before| before != text(&rt)) {
                // What was selected over blocks goes first, and what is typed is a change in the tag then.
                opened = around(&rt).map(|around| (around, None));
            }
            continue;
        }
        let Some((_, Some(first))) = opened.as_ref().filter(|_| page(&rt).selected.is_none())
        else {
            // In text it takes the keyboard from the page.
            continue;
        };
        let before = text(&rt).to_owned();
        press(&mut rt, Key::Escape);
        prop_assert_eq!(text(&rt), first, "from {:?}", before);
        if before != *first {
            hit(&mut rt, 'z');
            prop_assert_eq!(text(&rt), &before);
            press(&mut rt, Key::Escape);
            prop_assert_eq!(text(&rt), first, "again from {:?}", before);
        }
    }
    undo_all(&mut rt);
    prop_assert_eq!(text(&rt), source);
    Ok(())
}

/// A command for what is around the code leaves the tag open, if it finds the same fence. Then Escape gives what the
/// command alone does and goes to the start of the code, and the undos give the first text.
fn check_around(source: &str, of: usize, command: Command) -> Result<(), TestCaseError> {
    let open = |typed: &str| {
        let mut rt = open_at(source, source.len() as u32);
        let tags = tags(&rt);
        let (piece, _) = *tags.get(of % tags.len().max(1))?;
        open_tag_of(&mut rt, piece);
        keys(&mut rt, typed);
        run(&mut rt, command);
        Some(rt)
    };
    let Some((alone, mut rt)) = open("").zip(open("zz")) else {
        return Ok(());
    };
    if let Where::Language(piece) = page(&rt).active.place
        && page(&rt).selected.is_none()
    {
        press(&mut rt, Key::Escape);
        prop_assert_eq!(text(&rt), text(&alone), "{:?}", command);
        let start = page(&rt).code_start(text(&rt), piece);
        prop_assert_eq!(page(&rt).caret(), start, "{:?}", command);
    }
    undo_all(&mut rt);
    prop_assert_eq!(text(&rt), source);
    Ok(())
}

/// What is done around the code while its tag is open.
#[derive(Clone, Debug)]
enum Around {
    Nothing,
    Run(Command),
    /// Tab with the whole page selected, or Shift+Tab. Where there is no item it changes nothing.
    TabOverAll(bool),
}

/// Code in a paragraph of its own, a quote or an item, with each place that the caret can have in it.
fn code_with_places() -> impl Strategy<Value = (String, Vec<u32>)> {
    let starts = [
        ("", ""),
        ("z\n\n", ""),
        ("> ", "> "),
        ("- ", "  "),
        ("> - ", ">   "),
        ("1. a\n\nb\n\n5. ", "   "),
    ];
    let line = prop::sample::select(vec!["", "mno", "pq"]);
    let lines = prop::collection::vec(line, 0..4);
    let code = (prop::sample::select(starts.to_vec()), lines, any::<bool>());
    code.prop_map(|((start, inner), lines, has_crlf)| {
        let ending = if has_crlf { "\r\n" } else { "\n" };
        let mut source = format!("{start}```rs\n").replace('\n', ending);
        let mut places = Vec::new();
        // The first line tells where the code starts.
        for line in ["uvw"].into_iter().chain(lines) {
            source += inner;
            let at = source.len();
            places.extend((at..=at + line.len()).map(|at| at as u32));
            source += line;
            source += ending;
        }
        source.extend([inner, "```", ending]);
        (source, places)
    })
}

/// The keys that leave the tag put the caret at the start of the code, wherever it was in it, whatever was selected there
/// and whatever was done since.
fn check_leaving(
    (source, places): &(String, Vec<u32>),
    (from, to): (usize, usize),
    typed: &str,
    around: &Around,
    last: &Key,
) -> Result<(), TestCaseError> {
    let (from, to) = (from % places.len(), to % places.len());
    let mut rt = open_at(source, places[0]);
    put_caret(&mut rt, places[from]);
    let key = if to < from { Key::Left } else { Key::Right };
    for _ in 0..from.abs_diff(to) {
        press_with(&mut rt, key.clone(), shift());
    }
    click_tag(&mut rt, 0);
    keys(&mut rt, typed);
    match around {
        Around::Nothing => {}
        Around::Run(command) => run(&mut rt, *command),
        Around::TabOverAll(has_shift) => {
            select_page(&mut rt);
            do_act(&mut rt, &Act::Press(Key::Tab, *has_shift));
            // Takes the selection away.
            press(&mut rt, Key::Escape);
        }
    }
    if matches!(page(&rt).active.place, Where::Language(_)) && page(&rt).selected.is_none() {
        press(&mut rt, last.clone());
        let now = text(&rt);
        prop_assert_eq!(
            Some(page(&rt).caret() as usize),
            now.find("uvw"),
            "in {:?}",
            now
        );
        prop_assert!(page(&rt).ends().range().is_empty());
    }
    undo_all(&mut rt);
    prop_assert_eq!(text(&rt), source);
    Ok(())
}

/// A line that is a fence or becomes one, with marks in what follows it, and what is above and below.
fn line_of_marks() -> impl Strategy<Value = (String, usize)> {
    let of = |all: &[&'static str]| prop::sample::select(all.to_vec());
    let info = prop::collection::vec(of(&["a", "`", "~", " ", "~~~", "```", "rs"]), 0..4);
    (
        of(&["", "z\n\n", "z\n"]),
        of(&["", "> ", "- ", "1.  "]),
        of(&["```", "~~~", "````", "``", ""]),
        info,
        of(&[
            "",
            "\nx",
            "\n\nx",
            "\r\nb\r\n",
            "\n- b",
            "\nx\ny",
            "\n~~~c\ny",
            "\n```\n```c",
        ]),
    )
        .prop_map(|(above, level, marks, info, below)| {
            let start = [above, level, marks].concat();
            let at = start.len();
            (start + &info.concat() + below, at)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn what_changes_around_code_leaves_the_old_name(
        source in nested(),
        of in any::<usize>(),
        command in prop::sample::select([&Command::AROUND[..], &Command::NUMBERING].concat()),
    ) {
        check_around(&source, of, command)?;
    }

    #[test]
    fn leaving_the_tag_goes_to_the_start_of_the_code(
        code in code_with_places(),
        ends in any::<(usize, usize)>(),
        typed in prop::sample::select(vec!["", "js", "rust"]),
        around in prop_oneof![
            Just(Around::Nothing),
            prop::sample::select([&Command::AROUND[..], &Command::NUMBERING].concat())
                .prop_map(Around::Run),
            any::<bool>().prop_map(Around::TabOverAll),
        ],
        last in prop::sample::select(vec![Key::Enter, Key::Tab, Key::Escape]),
    ) {
        check_leaving(&code, ends, typed, &around, &last)?;
    }

    #[test]
    fn escape_gives_the_document_as_it_was_when_the_tag_opened(
        (source, at) in line_of_marks(),
        typed in prop::sample::select(vec!["", "```", "~~~", "js"]),
        acts in prop::collection::vec(marks_act(), 1..14),
    ) {
        check_escape(&source, at, typed, &acts)?;
    }

    #[test]
    fn keys_in_a_tag_change_only_what_follows_the_fence(
        source in nested(),
        of in any::<usize>(),
        acts in prop::collection::vec(act(), 1..12),
        is_undone in any::<bool>(),
    ) {
        check_keys(&source, of, &acts, is_undone)?;
    }

    #[test]
    fn only_the_name_changes_in_random_documents(source in nested()) {
        check_names(&source)?;
    }
}
