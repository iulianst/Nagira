//! After any edit, the pieces brought up to date are those of the text split afresh.

use nagira_core::replacement::is_inside_crlf;
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::{Split, split};
use proptest::prelude::*;

mod common;

const SNIPPETS: [&str; 26] = [
    "", "x", " ", "\n", "\n\n", "\r\n", "\r", "#", "# ", "- ", "> ", "1. ", "```", "```\n", "---",
    "\n---\n", "+++\n", "===", "    ", "\t", "<div>", "<!--", "-->", "|", "[a]: x", "*`",
];

/// An edit at a place given as a share of the text: where, how many bytes go, and what comes.
type Edit = (f64, usize, &'static str);

fn edits(count: usize) -> impl Strategy<Value = Vec<Edit>> {
    let length = prop_oneof![Just(0), Just(0), 0_usize..30];
    let snippet = prop::sample::select(SNIPPETS.to_vec());
    prop::collection::vec((0.0..=1.0, length, snippet), count)
}

/// Several documents in a row, some of them after what is or could become front matter.
fn document() -> impl Strategy<Value = String> {
    let starts = prop::sample::select(vec![
        "",
        "---\nk: v\n---\n\n",
        "---\nk: v\n",
        "+++\nk = 1\n\n",
    ]);
    let gap = prop::sample::select(vec!["\n", "\n\n"]);
    let documents = prop::collection::vec(common::nested(), 1..6);
    (starts, documents, gap)
        .prop_map(|(start, documents, gap)| format!("{start}{}", documents.join(gap)))
}

/// Makes the edits one after another, and checks the pieces after each.
fn check(text: &str, edits: &[Edit]) -> Result<(), String> {
    let mut text = text.to_owned();
    let mut pieces: Split = split(&text);
    for &(at, length, snippet) in edits {
        let whole = |at: usize| text.is_char_boundary(at) && !is_inside_crlf(&text, at);
        let mut start = (text.len() as f64 * at) as usize;
        while !whole(start) {
            start -= 1;
        }
        let mut end = (start + length).min(text.len());
        while !whole(end) {
            end += 1;
        }
        let made = Replacement {
            range: ByteRange::new(start as u32, end as u32),
            text: snippet.to_owned(),
        }
        .apart(&text);
        let after = made.apply(&text).ok_or("the range does not fit")?;
        pieces.update(&after, &made);
        if pieces != split(&after) {
            return Err(format!("{made:?} in {text:?}"));
        }
        text = after;
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn edits_of_a_document_give_the_pieces_of_a_fresh_split(
        text in document(),
        edits in edits(6),
    ) {
        prop_assert_eq!(check(&text, &edits), Ok(()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn edits_of_every_file_give_the_pieces_of_a_fresh_split(edits in edits(4)) {
        for (name, text) in common::files() {
            check(&text, &edits).unwrap_or_else(|problem| panic!("{name}: {problem:.500}"));
        }
    }
}
