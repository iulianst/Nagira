//! Edits beside links whose label has a formula, compared with links whose label has none.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::{Kept, Spot, delete_between, insert};
use nagira_markdown::split;
use proptest::prelude::*;

/// Stands for the link.
const LINK: &str = "L";
const WORDS: [&str; 18] = [
    LINK, LINK, LINK, "a", " ", " ", "*", "**", "`", "!", "[", "[", "]", "](u)", "[b]", "(v)",
    "\n", "<i>",
];
const PREFIXES: [&str; 5] = ["", "", "# ", "> ", "- "];
const TYPED: [&str; 7] = ["s", " ", "*", "`", "[", "]", "("];
const LABELS: [&str; 2] = ["[$x$]", "[qqq]"];

#[derive(Clone, Copy, Debug)]
enum Edit {
    Type(&'static str),
    Delete(usize),
}

fn edits() -> impl Strategy<Value = Edit> {
    prop_oneof![
        3 => proptest::sample::select(&TYPED[..]).prop_map(Edit::Type),
        2 => (1..4_usize).prop_map(Edit::Delete),
    ]
}

/// The document after `edit` before the word `at` of `words`, with `label` for each link.
fn after(words: &[&str], at: usize, edit: Edit, label: &str) -> Option<String> {
    let end = format!("\n\n{label}: u\n[b]: w");
    let source = |words: &[&str]| words.concat().replace(LINK, label);
    let text = source(words) + &end;
    let place = |at: usize| source(&words[..at.min(words.len())]).len() as u32;
    let split = split(&text);
    let caret = place(at);
    let made = match edit {
        Edit::Type(typed) => {
            let spot = Spot::find(&text, LineEnding::Lf, &split, caret)?;
            insert(spot, ByteRange::new(caret, caret), typed, &Kept::default())
        }
        Edit::Delete(count) => {
            let gone = ByteRange::new(caret, place(at + count));
            delete_between(&text, LineEnding::Lf, &split, gone)
        }
    };
    made?.made.apply(&text)
}

proptest! {
    #[test]
    fn a_label_with_a_formula_is_as_one_without(
        prefix in proptest::sample::select(&PREFIXES[..]),
        words in proptest::collection::vec(proptest::sample::select(&WORDS[..]), 1..9),
        at in 0..9_usize,
        edit in edits(),
    ) {
        let words = [&[prefix][..], &words].concat();
        let at = 1 + at % words.len();
        // Text at the edge of a plain link can go into it.
        let is_at_link = words[at - 1] == LINK || words.get(at) == Some(&LINK);
        if is_at_link && matches!(edit, Edit::Type(_)) {
            return Ok(());
        }
        let [own, plain] = LABELS.map(|label| after(&words, at, edit, label));
        // Which brackets are the label of which can change where they touch, and a formula that becomes one is kept.
        let touch = |text: &Option<String>| text.as_ref().is_some_and(|text| text.contains("]["));
        // A link with an address of its own has no label, so its formula can get other signs.
        let is_apart = !words.concat().contains("L(") && !words.concat().replace(LINK, "[]").contains("][") && !touch(&own) && !touch(&plain);
        if !is_apart {
            return Ok(());
        }
        let own = own.map(|text| text.replace("$x$", "qqq"));
        prop_assert_eq!(own, plain, "{:?} at {} of {:?}", edit, at, words);
    }
}
