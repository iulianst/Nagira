//! What a command makes of a document with a selection between `«` and `»`.

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, dominant};
use nagira_markdown::edit::{BlockType, Shifted, set_block};
use nagira_markdown::{Split, split};

/// `marked` without the marks of the selection, and where that is.
pub fn selected(marked: &str) -> (String, ByteRange) {
    let start = marked.find('«').expect("a start");
    let text = marked.replacen('«', "", 1);
    let end = text.find('»').expect("an end");
    let range = ByteRange::new(start as u32, end as u32);
    (text.replacen('»', "", 1), range)
}

/// `text` with the marks of the selection.
pub fn marked(text: &str, range: ByteRange) -> String {
    let (start, end) = (range.start as usize, range.end as usize);
    [&text[..start], "«", &text[start..end], "»", &text[end..]].concat()
}

/// Runs the command in each line ending.
fn run(
    name: &str,
    command: impl Fn(&str, LineEnding, &Split, ByteRange) -> Option<Shifted>,
    before: &str,
    after: Option<&str>,
) {
    for ending in ["\n", "\r\n", "\r"] {
        let marked_text = before.replace('\n', ending);
        let (text, range) = selected(&marked_text);
        let made = command(&text, dominant(&text), &split(&text), range).map(|shifted| {
            assert_eq!(shifted.edited.caret, shifted.range.end, "{name} {before:?}");
            let made = shifted.edited.made.apply(&text).expect("the range fits");
            marked(&made, shifted.range)
        });
        // A text without a line break gets one in the default ending.
        let ending = if before.contains('\n') { ending } else { "\n" };
        let after = after.map(|after| after.replace('\n', ending));
        assert_eq!(made, after, "{name} {marked_text:?}");
    }
}

pub fn changes(
    name: &str,
    command: impl Fn(&str, LineEnding, &Split, ByteRange) -> Option<Shifted>,
    before: &str,
    after: &str,
) {
    run(name, command, before, Some(after));
}

pub fn stays(
    name: &str,
    command: impl Fn(&str, LineEnding, &Split, ByteRange) -> Option<Shifted>,
    before: &str,
) {
    run(name, command, before, None);
}

/// Checks that the blocks are made `to`.
pub fn makes(to: BlockType, before: &str, after: &str) {
    changes(
        &format!("{to:?}"),
        |text, ending, split, range| set_block(text, ending, split, range, to),
        before,
        after,
    );
}

pub fn does_nothing(to: BlockType, before: &str) {
    stays(
        &format!("{to:?}"),
        |text, ending, split, range| set_block(text, ending, split, range, to),
        before,
    );
}
