//! Enter on the line of a fence that was just typed ends the code, and all below reads as before.

use std::time::Instant;

use nagira_core::ByteRange;
use nagira_core::history::{Change, History, Step, StepKind};
use nagira_core::newline::{LineEnding, dominant};
use nagira_markdown::edit::{Edited, Kept, Spot, end_code, insert, insert_on_row};
use nagira_markdown::{Level, Piece, PieceKind, Split, split};
use proptest::prelude::*;

mod common;

/// A document with a caret.
struct Typed {
    text: String,
    ending: LineEnding,
    caret: u32,
    kept: Kept,
}

impl Typed {
    fn spot<'a>(&'a self, split: &'a Split) -> Option<Spot<'a>> {
        Spot::find(&self.text, self.ending, split, self.caret)
    }

    fn make(&mut self, edited: Option<Edited>) -> bool {
        let Some(edited) = edited else {
            return false;
        };
        self.text = edited.made.apply(&self.text).expect("the range fits");
        self.caret = edited.caret;
        self.kept = edited.kept;
        true
    }

    /// Types each character as the page does.
    fn types(&mut self, new: &str) {
        for letter in new.chars() {
            let (letter, split) = (letter.to_string(), split(&self.text));
            let place = ByteRange::new(self.caret, self.caret);
            let edited = match self.spot(&split) {
                Some(at) => insert(at, place, &letter, &self.kept),
                None => insert_on_row(
                    &self.text,
                    self.ending,
                    &split,
                    self.caret,
                    &letter,
                    &self.kept,
                ),
            };
            self.make(edited);
        }
    }

    /// Ends the code whose fence the caret is on. Returns whether something was written.
    fn enter(&mut self) -> bool {
        let split = split(&self.text);
        let edited = self.spot(&split).and_then(end_code);
        self.make(edited)
    }

    fn shown(&self) -> String {
        let (before, after) = self.text.split_at(self.caret as usize);
        format!("{before}¦{after}")
    }
}

/// The document of `shown`, with the caret where its `¦` is.
fn document(shown: &str, ending: LineEnding) -> Typed {
    let caret = shown.find('¦').expect("the caret is marked");
    Typed {
        text: shown.replacen('¦', "", 1),
        ending,
        caret: caret as u32,
        kept: Kept::default(),
    }
}

/// Types `new` at the `¦` of `before` and ends the code, in every line ending.
fn ends(before: &str, new: &str, after: &str) {
    for ending in [LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr] {
        let styled = |text: &str| text.replace('\n', ending.as_str());
        let mut doc = document(&styled(before), ending);
        doc.types(new);
        assert!(doc.enter(), "{new:?} in {before:?}");
        assert_eq!(doc.shown(), styled(after), "{new:?} in {before:?}");
    }
}

#[test]
fn a_typed_fence_gets_its_end() {
    ends("¦", "```", "```\n¦\n```");
    ends("¦", "~~~", "~~~\n¦\n~~~");
    ends("¦", "`````", "`````\n¦\n`````");
    ends("¦", "~~~~", "~~~~\n¦\n~~~~");
    for info in ["rust", "mermaid", "math", "a b"] {
        ends("¦", &format!("```{info}"), &format!("```{info}\n¦\n```"));
    }
    ends("¦", "~~~a~", "~~~a~\n¦\n~~~");
    // The last fence character can be all that was missing.
    ends("``¦", "`", "```\n¦\n```");
    ends("`¦`", "`", "```\n¦\n```");
}

#[test]
fn a_document_keeps_the_end_it_had() {
    ends("a\n\n¦", "```", "a\n\n```\n¦\n```");
    ends("a\n\n¦\n", "```", "a\n\n```\n¦\n```\n");
    ends("¦\n", "```", "```\n¦\n```\n");
    ends("¦\n\na\n", "```", "```\n¦\n```\n\na\n");
}

#[test]
fn what_is_below_stays_what_it_was() {
    ends("a\n\n¦\n\nb\n", "```", "a\n\n```\n¦\n```\n\nb\n");
    // Its fences would be taken for the end of the new code.
    ends(
        "¦\n\n```\nb\n```\n\nc",
        "```",
        "```\n¦\n```\n\n```\nb\n```\n\nc",
    );
    ends(
        "¦\n\n```js\nb\n```\n\nc",
        "```rust",
        "```rust\n¦\n```\n\n```js\nb\n```\n\nc",
    );
    ends("¦\n\n```\nb\n", "```", "```\n¦\n```\n\n```\nb\n");
    ends("¦\n\n~~~\nb\n~~~", "```", "```\n¦\n```\n\n~~~\nb\n~~~");
    // The caret is in the paragraph above, so no blank line comes with the text.
    ends("``¦\n# b", "`", "```\n¦\n```\n# b");
    ends("``¦\n---", "`", "```\n¦\n```\n---");
    ends("``¦\n- b", "`", "```\n¦\n```\n- b");
    ends("``¦\nb", "`", "```\n¦\n```\nb");
    ends("``¦\n| b |\n|---|", "`", "```\n¦\n```\n| b |\n|---|");
    // The line right below opens other code.
    ends("``¦\n```\nb\n```\nc", "`", "```\n¦\n```\n```\nb\n```\nc");
    ends(
        "- ``¦\n  ```\n  b\n  ```\n- c",
        "`",
        "- ```\n  ¦\n  ```\n  ```\n  b\n  ```\n- c",
    );
    // Text typed in an empty row gets a blank line below it by itself.
    ends("a\n\n¦\n# b", "```", "a\n\n```\n¦\n```\n\n# b");
}

#[test]
fn the_new_lines_have_the_marks_around_them() {
    ends("- ¦", "```", "- ```\n  ¦\n  ```");
    ends("- ¦\n- b", "```", "- ```\n  ¦\n  ```\n- b");
    ends("10. ¦", "```", "10. ```\n    ¦\n    ```");
    ends(
        "- a\n  - ¦\n- b",
        "```",
        "- a\n  - ```\n    ¦\n    ```\n- b",
    );
    ends(
        "- a\n\n  ¦\n\n  b",
        "```",
        "- a\n\n  ```\n  ¦\n  ```\n\n  b",
    );
    ends(
        "- [ ] a\n\n  ¦\n- [x] b",
        "```",
        "- [ ] a\n\n  ```\n  ¦\n  ```\n\n- [x] b",
    );
    ends("> ¦", "```", "> ```\n> ¦\n> ```");
    ends(
        "> a\n>\n> ¦\n>\n> b",
        "```",
        "> a\n>\n> ```\n> ¦\n> ```\n>\n> b",
    );
    ends("> > ¦", "```", "> > ```\n> > ¦\n> > ```");
    ends("- > ¦", "```", "- > ```\n  > ¦\n  > ```");
    ends("> - ¦", "```", "> - ```\n>   ¦\n>   ```");
    // The marks are those of the line of the fence.
    ends("> ``¦\n>b", "`", "> ```\n> ¦\n> ```\n>b");
    ends("  ``¦", "`", "  ```\n  ¦\n  ```");
    ends("-\t``¦", "`", "-\t```\n    ¦\n    ```");
    ends(">\t``¦", "`", ">\t```\n>   ¦\n>   ```");
    ends("- a\n\n\t``¦", "`", "- a\n\n\t```\n    ¦\n    ```");
}

#[test]
fn code_that_ends_right_below_gets_no_second_end() {
    for before in ["``¦\n```", "``¦\n```\n\na", "> ``¦\n> ```", "- ``¦\n  ```"] {
        let mut doc = document(before, LineEnding::Lf);
        doc.types("`");
        assert!(!doc.enter(), "{before:?}");
    }
    // What is around the code has ended there, so that line is not its end.
    ends("> ``¦\n```", "`", "> ```\n> ¦\n> ```\n```");
    ends("- ``¦\n```", "`", "- ```\n  ¦\n  ```\n```");
}

/// Types `new` at the `¦` of `before`, in every line ending.
fn types(before: &str, new: &str, after: &str) {
    for ending in [LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr] {
        let styled = |text: &str| text.replace('\n', ending.as_str());
        let mut doc = document(&styled(before), ending);
        doc.types(new);
        assert_eq!(doc.shown(), styled(after), "{new:?} in {before:?}");
    }
}

/// Puts `new` in at once, as a paste or an input method does.
fn pastes(before: &str, new: &str, after: &str) {
    let mut doc = document(before, LineEnding::Lf);
    let split = split(&doc.text);
    let place = ByteRange::new(doc.caret, doc.caret);
    let edited = doc
        .spot(&split)
        .and_then(|at| insert(at, place, new, &doc.kept));
    assert!(doc.make(edited));
    assert_eq!(doc.shown(), after, "{new:?} in {before:?}");
}

#[test]
fn an_end_typed_above_the_end_takes_its_place() {
    for below in [
        "",
        "\n",
        "\n\nb\n\n# c",
        "\nb",
        "\n\n| b |\n|---|",
        "\n\n```\nb\n```",
        "\n\n```js\nb\n```",
        "\n\n```\nb",
    ] {
        types(
            &format!("```\nx\n¦\n```{below}"),
            "```",
            &format!("```\nx\n```¦{below}"),
        );
    }
    types("~~~a\nx\n¦\n~~~\nb", "~~~", "~~~a\nx\n~~~¦\nb");
    types("```\n¦\n```\n\nb", "```", "```\n```¦\n\nb");
    types("```\nx\n¦``\n```\n\nb", "`", "```\nx\n```¦\n\nb");
    types(
        "- ```\n  x\n  ¦\n  ```\n- b",
        "```",
        "- ```\n  x\n  ```¦\n- b",
    );
    types(
        "> ```\n> x\n> ¦\n> ```\n>\n> b",
        "```",
        "> ```\n> x\n> ```¦\n>\n> b",
    );
    types(
        "> - ```\n>   ¦\n>   ```\n\nb",
        "```",
        "> - ```\n>   ```¦\n\nb",
    );
    let long = "x\n".repeat(200);
    let (before, after) = (
        format!("```\n{long}¦\n```\nb"),
        format!("```\n{long}```¦\nb"),
    );
    types(&before, "```", &after);
}

#[test]
fn the_end_that_was_there_stays_as_it_is() {
    types("```\nx\n¦\n  `````  \nb", "```", "```\nx\n  `````¦  \nb");
    types("```\nx\n¦\n```\nb", "  ```", "```\nx\n```¦\nb");
    types("  ```\n  x\n  ¦\n ```\nb", "```", "  ```\n  x\n ```¦\nb");
    types(">```\n> x\n> ¦\n>```\n\nb", "```", ">```\n> x\n>```¦\n\nb");
    // The line that goes has another line ending than the end.
    let mut doc = document("```\r\nx\n¦\r\n```\nb", LineEnding::Lf);
    doc.types("```");
    assert_eq!(doc.shown(), "```\r\nx\n```¦\nb");
}

#[test]
fn an_end_pasted_above_the_end_takes_its_place() {
    pastes("```\n¦\n```\n\nb", "`````", "```\n```¦\n\nb");
    pastes("```\n¦\n```\n\nb", "x\n```", "```\nx\n```¦\n\nb");
    // Whole lines, as they are copied.
    pastes("```\nx\n¦\n```\n\nb", "```\n", "```\nx\n```¦\n\nb");
    pastes("```¦\n```\n\nb", "\n```\n", "```\n```¦\n\nb");
    pastes("> ```¦\n> ```\n\nb", "x\n```\n", "> ```x\n> ```¦\n\nb");
    pastes("> ```\n¦> ```\n\nb", "x\n```\n", "> ```\n> x\n> ```¦\n\nb");
    pastes(">```\n¦>\n>```\n\nb", "```\n", ">```\n>```¦\n\nb");
    pastes("```\n¦\n```\n\nb", "x\n```\r\n", "```\nx\n```¦\n\nb");
    pastes(
        "> ```\n> ¦\n> ```\n\nb",
        "x\n```\n",
        "> ```\n> x\n> ```¦\n\nb",
    );
}

#[test]
fn a_line_that_is_no_end_or_not_right_above_it_stays() {
    // Too short, not alone, of the other kind, or indented code.
    types("````\n¦\n````\nb", "```", "````\n```¦\n````\nb");
    types("```\n¦x\n```\nb", "```", "```\n```¦x\n```\nb");
    types("```\n¦\n```\nb", "x```", "```\nx```¦\n```\nb");
    types("```\n¦\n```\nb", "~~~", "```\n~~~¦\n```\nb");
    types("```\n¦\n```\nb", "    ```", "```\n    ```¦\n```\nb");
    // More code follows.
    types("```\n¦\nx\n```\nb", "```", "```\n```¦\nx\n```\nb");
    types("```\n¦\n\n```\nb", "```", "```\n```¦\n\n```\nb");
    // The code has no end, or its last line opens other code.
    types("```\nx\n¦", "```", "```\nx\n```¦");
    pastes(
        "```\n¦\n```\n\nb",
        "x\n```\n\n```",
        "```\nx\n```\n\n```¦\n```\n\nb",
    );
    // More than a line break is behind it, or the text that was there.
    pastes("```\n¦\n```\n\nb", "```\n\n", "```\n```\n\n¦\n```\n\nb");
    pastes("```\n¦\n```\n\nb", "```\nx", "```\n```\nx¦\n```\n\nb");
    pastes("```\n¦x\n```\n\nb", "```\n", "```\n```\n¦x\n```\n\nb");
    pastes("```\n¦\n```\n\nb", "```\n>", "```\n```\n>¦\n```\n\nb");
    // Only without the line break would it be a fence.
    pastes("```\n¦`\n```", "``\n", "```\n``\n¦`\n```");
    pastes("```\n¦`\n```", "```\n", "```\n```\n¦`\n```");
    // The end below is none of the code that came with the paste.
    for pasted in ["x\n```\n\n````\ny\n````", "```\n- ```\n  y\n  ```"] {
        let after = format!("```\n{pasted}¦\n```\n\nb");
        pastes("```\n¦\n```\n\nb", pasted, &after);
    }
    // The two line breaks do not become one.
    let mut doc = document("```\ne¦\n```\r\r", LineEnding::Cr);
    let was = split(&doc.text);
    let place = ByteRange::new(doc.caret, doc.caret);
    let edited = doc
        .spot(&was)
        .and_then(|at| insert(at, place, " ```\r\r", &doc.kept));
    let (made, _) = edited.expect("an edit").made.apart_at(&doc.text, doc.caret);
    doc.text = made.apply(&doc.text).expect("the range fits");
    assert_eq!(doc.text, "```\ne ```\r\r\n\n```\r\r");
    types("---\na: b\n¦\n---\n", "---", "---\na: b\n---¦\n---\n");
}

#[test]
fn front_matter_gets_no_end() {
    let doc = document("---¦\na: b\n---\n", LineEnding::Lf);
    let split = split(&doc.text);
    assert_eq!(doc.spot(&split).and_then(end_code), None);
}

/// What a piece reads as: what it is, what is around it, and its text.
type Read = (PieceKind, Vec<Level>, String);

fn read(text: &str, split: &Split) -> Vec<Read> {
    let read = |piece: &Piece| {
        let mut at = piece.content.start as usize;
        let mut words = String::new();
        for line in text[at..piece.content.end as usize].split_inclusive(['\r', '\n']) {
            words.push_str(&line[piece.line_prefix(text, at).min(line.len())..]);
            at += line.len();
        }
        (piece.kind, piece.levels.clone(), words)
    };
    split.pieces.iter().map(read).collect()
}

/// Whether `after` is `before` with one more block, of which `is_new` holds.
fn has_one_more(before: &[Read], after: &[Read], is_new: impl Fn(&Read) -> bool) -> bool {
    let above = before
        .iter()
        .zip(after)
        .take_while(|(before, after)| before == after)
        .count();
    // Equal blocks can be above and below.
    after.len() == before.len() + 1
        && (0..=above).any(|at| is_new(&after[at]) && before[at..] == after[at + 1..])
}

/// The places on empty rows that are in no block, as the caret is there.
fn rows(text: &str, split: &Split) -> Vec<u32> {
    let mut start = 0;
    let mut rows = Vec::new();
    let mut lines: Vec<&str> = text.split_inclusive(['\r', '\n']).collect();
    lines.push("");
    for line in lines {
        let row = line.trim_end_matches(['\r', '\n']);
        let caret = (start + row.len()) as u32;
        let is_blank = row.trim_matches([' ', '\t', '>']).is_empty();
        let is_inside = text[..start].ends_with('\r') && line == "\n";
        if is_blank && !is_inside && Spot::find(text, dominant(text), split, caret).is_none() {
            rows.push(caret);
        }
        start += line.len();
    }
    rows
}

/// Types `fence` in each empty row, item and quote of `source`, presses Enter and types an end. Returns how many of them took it.
fn check(source: &str, fence: &str) -> Result<usize, String> {
    let whole = split(source);
    let before = read(source, &whole);
    let mut count = 0;
    for caret in rows(source, &whole) {
        count += usize::from(check_at(source, &before, caret, fence)?);
    }
    for (at, piece) in whole.pieces.iter().enumerate() {
        if piece.kind == PieceKind::Empty {
            // The code takes its place.
            let mut others = before.clone();
            others.remove(at);
            count += usize::from(check_at(source, &others, piece.content.start, fence)?);
        }
    }
    Ok(count)
}

/// Does so at `caret`. All blocks but the new one have to be `others`. Returns whether the fence was one there.
fn check_at(source: &str, others: &[Read], caret: u32, fence: &str) -> Result<bool, String> {
    let doc = || Typed {
        text: source.to_owned(),
        ending: dominant(source),
        caret,
        kept: Kept::default(),
    };
    // Any text there can change the blocks around it, such as the list it parts.
    let mut plain = doc();
    plain.types("z");
    let is_text = |new: &Read| new.0 == PieceKind::Paragraph && new.2 == "z";
    if !has_one_more(others, &read(&plain.text, &split(&plain.text)), is_text) {
        return Ok(false);
    }
    let mut typed = doc();
    typed.types(fence);
    let open = typed.text.clone();
    let is_fence = |at: Spot<'_>| at.split.pieces[at.piece].language(at.text).is_some();
    // Behind the box of a task it is text.
    if !typed.spot(&split(&open)).is_some_and(is_fence) {
        return Ok(false);
    }
    let fail = |what: &str, after: &Typed| {
        let after = after.shown();
        Err(format!(
            "{what} at {caret}\n{source:?}\n{open:?}\n{after:?}"
        ))
    };
    if !typed.enter() {
        return fail("no end", &typed);
    }
    let is_code = |new: &Read| {
        let is_closed = matches!(new.0, PieceKind::Code(Some(fence)) if fence.closed);
        is_closed && new.2.is_empty()
    };
    if !has_one_more(others, &read(&typed.text, &split(&typed.text)), is_code) {
        return fail("other blocks", &typed);
    }
    let place = caret as usize;
    if !typed.text.starts_with(&source[..place]) || !typed.text.ends_with(&source[place..]) {
        return fail("other bytes", &typed);
    }
    if !undoes([source, &open, &typed.text]) {
        return fail("no way back", &typed);
    }
    if fence.ends_with("math") {
        // In a formula it is TeX, and the fences get longer.
        return Ok(true);
    }
    // An end typed there by hand is the same end.
    let (ended, marks) = (
        typed.text.clone(),
        fence.trim_end_matches(|c| c != '`' && c != '~'),
    );
    typed.types(marks);
    if !has_one_more(others, &read(&typed.text, &split(&typed.text)), is_code) {
        return fail("other blocks after a typed end", &typed);
    }
    let is_line_gone = typed.text.len() < ended.len() && typed.text.ends_with(&source[place..]);
    if !is_line_gone || !typed.text[..typed.caret as usize].ends_with(marks) {
        return fail("two ends", &typed);
    }
    Ok(true)
}

/// Whether the steps from each text to the next can be undone.
fn undoes(texts: [&str; 3]) -> bool {
    let mut history = History::default();
    for pair in texts.windows(2) {
        let change = Change::between(pair[0], pair[1], 0).expect("a change");
        let step = Step::new(StepKind::LineBreak, vec![change], (), ());
        history.record(step, false, Instant::now());
    }
    let mut text = texts[2].to_owned();
    let mut goes_back_to = |before: &str| history.undo(&mut text).is_some() && text == before;
    goes_back_to(texts[1]) && goes_back_to(texts[0])
}

const FENCES: [&str; 6] = ["```", "~~~", "````", "```rust", "~~~~ a", "``````math"];

#[test]
fn a_fence_in_any_empty_place_of_every_short_file_changes_nothing_else() {
    let files = common::files();
    let short = files.iter().filter(|(_, text)| text.len() < 20_000);
    let mut count = 0;
    for (name, text) in short {
        count += check(text, "```").unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
    }
    assert!(count > 100, "only {count} rows");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn a_fence_in_any_empty_place_changes_nothing_else(
        text in common::nested(),
        fence in prop::sample::select(FENCES.to_vec()),
    ) {
        if let Err(problem) = check(&text, fence) {
            prop_assert!(false, "{problem}");
        }
    }
}
