//! What kind of sign a character is, for the names of sites and headings and for plain addresses.

use rune_unicode::{GeneralCategory, general_category, is_variation_selector};

/// Whether `c` is a combining mark, which belongs to the sign before it.
#[must_use]
pub fn is_mark(c: char) -> bool {
    general_category(c).is_mark()
}

/// Whether `c` is a letter, a combining mark or a decimal digit of any script.
#[must_use]
pub fn is_word_sign(c: char) -> bool {
    let kind = general_category(c);
    kind.is_mark()
        || matches!(
            kind,
            GeneralCategory::UppercaseLetter
                | GeneralCategory::LowercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::ModifierLetter
                | GeneralCategory::OtherLetter
                | GeneralCategory::DecimalNumber
        )
}

/// Whether GitHub keeps `c` in the name of a heading, but for the space and the `-`. These are the signs of words, all
/// else that Unicode calls alphabetic, such as `Ⅷ` and `Ⓐ`, what connects words, such as `_`, and the two joiners, which
/// change how the letters beside them look.
#[must_use]
pub fn is_name_sign(c: char) -> bool {
    is_word_sign(c)
        || c.is_alphabetic()
        || general_category(c) == GeneralCategory::ConnectorPunctuation
        || matches!(c, '\u{200c}' | '\u{200d}')
}

/// Whether `c` is not seen, breaks the line, or changes the direction of the text. The space is none of these.
pub(crate) fn is_unseen(c: char) -> bool {
    let is_kind = match general_category(c) {
        GeneralCategory::Control
        | GeneralCategory::Format
        | GeneralCategory::LineSeparator
        | GeneralCategory::ParagraphSeparator
        // Some of these are kept for signs that are not seen, and the others have no look yet.
        | GeneralCategory::Unassigned => true,
        GeneralCategory::SpaceSeparator => c != ' ',
        _ => false,
    };
    is_kind || is_variation_selector(c) || is_blank_letter(c)
}

/// The letters, marks and symbols that show nothing.
fn is_blank_letter(c: char) -> bool {
    matches!(
        c,
        '\u{34f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{13441}'
            | '\u{13442}'
            | '\u{16fe4}'
            | '\u{1d159}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_marks_and_digits_make_words() {
        for c in [
            'a', 'Ü', 'ǅ', 'ʰ', '日', '\u{94d}', '\u{93f}', '\u{20dd}', '7', '٣',
        ] {
            assert!(is_word_sign(c), "{c:?}");
        }
        for c in [
            '_', '-', '.', '²', 'Ⅷ', '❤', '\u{2215}', ' ', '。', '\u{200d}',
        ] {
            assert!(!is_word_sign(c), "{c:?}");
        }
    }

    #[test]
    fn names_have_more_than_the_signs_of_words() {
        for c in [
            'a', '日', '\u{94d}', '\u{fe0f}', '٣', '_', '‿', '＿', 'Ⅷ', '〇', 'Ⓐ', '🅰', '\u{200c}',
            '\u{200d}',
        ] {
            assert!(is_name_sign(c), "{c:?}");
        }
        for c in [
            ' ', '-', '.', '‐', '²', '①', '🅊', '❤', '・', '\t', '\u{a0}', '\u{ad}', '\u{200b}',
            '\u{200e}', '\u{2060}', '\u{3000}', '\u{e000}',
        ] {
            assert!(!is_name_sign(c), "{c:?}");
        }
    }

    #[test]
    fn what_shows_nothing_is_unseen() {
        for c in [
            '\0',
            '\n',
            '\u{7f}',
            '\u{a0}',
            '\u{ad}',
            '\u{34f}',
            '\u{115f}',
            '\u{17b4}',
            '\u{180b}',
            '\u{200b}',
            '\u{200f}',
            '\u{2028}',
            '\u{2029}',
            '\u{202e}',
            '\u{2065}',
            '\u{2066}',
            '\u{2800}',
            '\u{3000}',
            '\u{3164}',
            '\u{fe0f}',
            '\u{feff}',
            '\u{ffa0}',
            '\u{fff0}',
            '\u{13441}',
            '\u{13442}',
            '\u{16fe4}',
            '\u{1d159}',
            '\u{e0001}',
            '\u{e0002}',
            '\u{e0100}',
            '\u{e0fff}',
        ] {
            assert!(is_unseen(c), "{c:?}");
        }
        for c in [' ', 'a', '/', '\u{301}', 'ü', '日', '❤', '\u{2215}'] {
            assert!(!is_unseen(c), "{c:?}");
        }
    }
}
