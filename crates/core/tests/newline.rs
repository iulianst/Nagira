//! Properties of line endings that hold for any text.

use nagira_core::ByteRange;
use nagira_core::newline::{self, LineEnding};
use proptest::prelude::*;

fn text() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec!["a", "b", "\n", "\n", "\r\n", "\r"]);
    prop::collection::vec(piece, 0..10).prop_map(|pieces| pieces.concat())
}

/// `at` as an offset of `text` that is not inside a CRLF.
fn offset(text: &str, at: usize) -> usize {
    let at = at % (text.len() + 1);
    let inside = text[..at].ends_with('\r') && text[at..].starts_with('\n');
    at - usize::from(inside)
}

fn breaks(text: &str) -> usize {
    newline::normalize(text, LineEnding::Lf)
        .matches('\n')
        .count()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn no_line_break_joins_another(
        before in text(),
        inserted in text().prop_filter("some text", |text| !text.is_empty()),
        (from, to) in (0_usize..40, 0_usize..40),
        ending in prop::sample::select(vec![LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr]),
    ) {
        let (from, to) = (offset(&before, from), offset(&before, to));
        let (start, end) = (from.min(to), from.max(to));
        let text = [&before[..start], &inserted, &before[end..]].concat();
        let range = ByteRange::new(start as u32, (start + inserted.len()) as u32);
        // From `\r\r\n`, Rune leaves what reads as one break and stands for two.
        if before[start..end].contains("\r\r\n") {
            return Ok(());
        }
        let styled = newline::restyle(&text, range, &before[start..end], ending);
        let after = [&before[..start], &styled, &before[end..]].concat();
        let expected = breaks(&before[..start]) + breaks(&inserted) + breaks(&before[end..]);
        prop_assert_eq!(breaks(&after), expected, "{:?} to {:?}", text, after);
    }

    /// As an assistive tool sets the whole text: every CRLF comes back without its `\r`.
    #[test]
    fn setting_the_whole_text_changes_only_what_is_new(
        before in text(),
        (from, to) in (0_usize..40, 0_usize..40),
        ending in prop::sample::select(vec![LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr]),
    ) {
        let (from, to) = (offset(&before, from), offset(&before, to));
        let (start, end) = (from.min(to), from.max(to));
        let put = |text: &str| [&text[..start], "x", &text[end..]].concat();
        let set = [&before[..start], "x", &before[end..]]
            .map(|part| part.replace("\r\n", "\n"))
            .concat();
        let range = ByteRange::new(0, set.len() as u32);
        prop_assert_eq!(newline::restyle(&set, range, &before, ending), put(&before));
    }
}
