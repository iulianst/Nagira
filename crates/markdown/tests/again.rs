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

#[test]
fn edits_around_a_long_diagram() {
    let code = "a --> b\n".repeat(200);
    let text = format!("top\n\n```mermaid\n{code}```\n\nend\n");
    let at = |part: &str| text.find(part).expect("a place");
    let closing = text.rfind("```").expect("a fence");
    for (from, to, new) in [
        (at("top"), at("top"), "x"),
        (at("end"), at("end") + 3, ""),
        (at("--> b") + 800, at("--> b") + 803, "---"),
        (at("--> b") + 800, at("--> b") + 800, "\n```\n"),
        (at("mermaid") + 7, at("mermaid") + 7, "x"),
        (at("mermaid"), at("mermaid") + 7, ""),
        (at("mermaid"), at("mermaid") + 7, "math"),
        (closing, closing + 3, ""),
        (closing + 2, closing + 3, ""),
        (at("```mermaid"), at("mermaid"), ""),
    ] {
        let made = Replacement {
            range: ByteRange::new(from as u32, to as u32),
            text: new.to_owned(),
        };
        let mut pieces = split(&text);
        let mut now = text.clone();
        // There and back.
        let back = Replacement {
            range: ByteRange::new(from as u32, (from + new.len()) as u32),
            text: text[from..to].to_owned(),
        };
        for made in [made, back] {
            now = made.apply(&now).expect("the range fits");
            pieces.update(&now, &made);
            assert_eq!(pieces, split(&now), "{from}..{to} {new:?}");
        }
        assert_eq!(now, text);
    }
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
