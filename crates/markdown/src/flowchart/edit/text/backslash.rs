//! The `\` of the old text, and where it can stay as it is.

use super::{New, Part, Piece};
use crate::flowchart::label::{Site, has_formula, signs_of};

impl New<'_> {
    /// The number of `part` if it is a `\` that is in the old text as it is.
    pub(super) fn bare_backslash(&self, part: Part) -> Option<usize> {
        match part {
            Part::Kept(number) if self.signs[number].source == "\\" => Some(number),
            _ => None,
        }
    }

    /// Whether a `\` stays that is as it was.
    pub(super) fn has_backslash(&self) -> bool {
        self.parts
            .iter()
            .any(|&part| self.bare_backslash(part).is_some())
    }

    /// Whether the `\` with this number shows as one before `behind` and the `end` of the text, in each version of Mermaid
    /// and in the engine. `next` is the part behind it.
    pub(super) fn backslash_stays(
        &self,
        number: usize,
        next: Option<&Piece<'_>>,
        behind: &str,
        end: &str,
    ) -> bool {
        // YAML reads each one in quotes, and all texts there get them.
        if self.site == Site::Settings
            || !self.is_safe_behind_backslash(behind) && !self.is_as_before(number, next, end)
        {
            return false;
        }
        let has_formula = has_formula(self.text);
        let read = |text: &str| {
            let breaks_line = |count| self.site.breaks_line(count, has_formula);
            signs_of(text, end.ends_with('"'), breaks_line)
        };
        let behind = format!("{behind}{end}");
        read(&format!("\\{behind}")) == format!("\\{}", read(&behind))
    }

    /// Whether the `\` with this number has the same behind it as before, in a text that is code or begins like it. Such a
    /// text cannot have the quotes that a `#92;` needs, and in code a `\` shows before a sign too.
    fn is_as_before(&self, number: usize, next: Option<&Piece<'_>>, end: &str) -> bool {
        let is_beside_same = match next {
            Some(next) => {
                next.is_same && matches!(next.part, Some(Part::Kept(own)) if own == number + 1)
            }
            None => number + 1 == self.signs.len(),
        };
        let is_code = !end.ends_with('"') && (end.starts_with('`') || self.text.starts_with('`'));
        is_beside_same && is_code && has_formula(self.text) == has_formula(self.old)
    }

    /// Whether each Mermaid shows a `\` as it is before `behind`, whatever else is in the text. It breaks the line before
    /// an `n`, and from version 13 on before an `N`. Before a sign it can leave the `\` out: version 11.12.2 in most
    /// texts, and others in those with Markdown or a formula. With a tag or a line break in the text, a blank that does
    /// not break is `&nbsp;` by then, and the end is the `</b>` of a `<b>` that is still open.
    fn is_safe_behind_backslash(&self, behind: &str) -> bool {
        let is_safe = behind.chars().next().is_none_or(|sign| {
            !sign.is_ascii() && sign != '\u{a0}'
                || matches!(sign, ' ' | '\t')
                || sign.is_ascii_alphanumeric() && !matches!(sign, 'n' | 'N')
        });
        is_safe && !(behind.trim().is_empty() && self.keeps_html())
    }

    /// Whether a tag stays that is no line break, or a comment.
    fn keeps_html(&self) -> bool {
        self.parts.iter().any(|&part| match part {
            Part::Kept(number) => {
                let own = &self.signs[number];
                own.is_tag() && own.shown != "\n"
            }
            Part::New(_) => false,
        })
    }
}
