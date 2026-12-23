//! Texts with what is selected between `«` and `»`, or with the caret at `|`.

use nagira_core::ByteRange;
use nagira_markdown::edit::Shifted;

/// `marked` without the marks of the selection or caret, and where that is.
pub fn selected(marked: &str) -> (String, ByteRange) {
    if let Some(caret) = marked.find('|').filter(|_| !marked.contains('«')) {
        let caret_range = ByteRange::new(caret as u32, caret as u32);
        return (marked.replacen('|', "", 1), caret_range);
    }
    let start = marked.find('«').expect("a start");
    let text = marked.replacen('«', "", 1);
    let end = text.find('»').expect("an end");
    (
        text.replacen('»', "", 1),
        ByteRange::new(start as u32, end as u32),
    )
}

/// `text` with the marks of the selection or caret.
pub fn marked(text: &str, range: ByteRange) -> String {
    let (start, end) = (range.start as usize, range.end as usize);
    if range.is_empty() {
        return [&text[..start], "|", &text[end..]].concat();
    }
    [&text[..start], "«", &text[start..end], "»", &text[end..]].concat()
}

/// Checks a command in each line ending. `expected` is `None` if it does nothing.
pub fn check(
    before: &str,
    expected: Option<&str>,
    command: impl Fn(&str, ByteRange) -> Option<Shifted>,
) {
    for ending in ["\n", "\r\n", "\r"] {
        let before = before.replace('\n', ending);
        let (text, range) = selected(&before);
        let after = command(&text, range).map(|shifted| {
            assert_eq!(shifted.edited.caret, shifted.range.end, "{before:?}");
            let after = shifted.edited.made.apply(&text).expect("the range fits");
            marked(&after, shifted.range)
        });
        let expected = expected.map(|text| text.replace('\n', ending));
        assert_eq!(after, expected, "from {before:?}");
    }
}
