//! Formulas typed key by key: what waits, and that the text of the document is never behind for long.

use nagira_core::newline::dominant;
use nagira_markdown::Signs;
use nagira_markdown::edit::Written;
use proptest::prelude::*;

use super::{apply, each, formulas, letters};

/// The corpus of the drawing.
const CORPUS: &str = include_str!("../../../ui/src/math/corpus.txt");

/// An open formula: the text of the document, and the TeX as it was typed.
struct Open {
    text: String,
    number: usize,
    first: Signs,
    tex: String,
    caret: usize,
}

impl Open {
    fn new(text: &str, number: usize) -> Self {
        let (tex, signs, _) = formulas(text)[number].clone();
        Self {
            text: text.to_owned(),
            number,
            first: signs.expect("it has signs"),
            tex,
            caret: 0,
        }
    }

    /// Makes `tex` of the TeX. Says whether that was done, and `None` once the formula went.
    fn write(&mut self, tex: &str, caret: usize) -> Option<bool> {
        let mut written = None;
        each(&self.text, |index, formula| {
            if index == self.number {
                written = Some(formula.write(Some(self.first), tex, caret));
            }
        });
        match written.expect("the formula is there") {
            Written::Edited { edited, shown, .. } => {
                self.text = apply(&self.text, &edited).expect("it can be made");
                (self.tex, self.caret) = shown.unwrap_or_else(|| (tex.to_owned(), caret));
                Some(true)
            }
            Written::Emptied(_) => None,
            Written::Refused => Some(false),
        }
    }

    fn signs(&self) -> Signs {
        formulas(&self.text)[self.number].1.expect("it has signs")
    }

    fn now(&self) -> String {
        formulas(&self.text)[self.number].0.clone()
    }
}

#[test]
fn each_formula_of_the_corpus_can_be_typed() {
    let is_tex = |line: &&str| !line.starts_with('#') && !line.is_empty();
    for around in [
        "a $x$ b",
        "$x$",
        "$$x$$",
        "$$\nx\n$$",
        "> - $$\n>   x\n>   $$",
        "| a |\n|---|\n| $x$ |",
    ] {
        for formula in CORPUS.lines().filter(is_tex) {
            let mut open = Open::new(around, 0);
            for (at, char) in formula.char_indices() {
                let end = at + char.len_utf8();
                let typed = &formula[..end];
                if typed.trim_end_matches('\\').is_empty() {
                    continue;
                }
                assert_eq!(
                    open.write(typed, end),
                    Some(true),
                    "{typed:?} in {:?}",
                    open.text
                );
                let is_command = typed.ends_with("\\ ");
                if !is_command {
                    assert_eq!(open.signs(), open.first, "{typed:?} in {:?}", open.text);
                }
            }
            assert_eq!(open.now(), formula.trim_end(), "in {around:?}");
            // And back again.
            for (at, _) in formula.char_indices().rev() {
                let left = &formula[..at];
                if left.trim_end_matches(['\\', ' ']).is_empty() {
                    break;
                }
                assert_eq!(
                    open.write(left, at),
                    Some(true),
                    "{left:?} in {:?}",
                    open.text
                );
            }
        }
    }
}

/// What is typed at a place of a formula of several lines.
const TYPED: [&str; 8] = ["y", "+", "- ", "# ", "=", "1. ", "> ", "\\alpha"];

/// Whether the line above the last one of `before` is only a marker. It begins a block once the next line is joined to it.
fn is_below_marker(before: &str) -> bool {
    let mut lines = before.rsplit('\n').skip(1).map(str::trim);
    let above = lines.find(|line| !line.is_empty());
    above.is_some_and(|line| ["+", "-", "1.", "#"].contains(&line))
}

/// Whether the line that ends at `at` is only a marker above another one like it. It is not told which of the two is new.
fn is_above_twin(tex: &str, at: usize) -> bool {
    let own = tex[..at].rsplit('\n').next().unwrap_or_default().trim();
    let below = tex[at..].strip_prefix('\n').unwrap_or_default();
    ["+", "-", "1.", "#"].contains(&own) && below.trim_start().starts_with(own)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn lines_stay_lines(
        ends in any::<bool>(),
        lines in prop::collection::vec(prop::sample::select(vec!["x", "a + b", "\\frac{a}{b}", "  c", "d \\\\"]), 1..5),
        (first, later) in prop::sample::select(vec![("", ""), ("> ", "> "), ("- ", "  "), ("a\n", ""), ("- ", "")]),
        after in prop::sample::select(vec!["", "\n", "\nb", "\n\nb"]),
        ending in prop::sample::select(vec!["\n", "\r\n", "\r"]),
        keys in prop::collection::vec((0.0..=1.0, prop::option::of(prop::sample::select(TYPED.to_vec()))), 1..6),
    ) {
        let end = if ends { "\n" } else { "" };
        let formula = format!("$${end}{}{end}$$", lines.join("\n"));
        let text = first.to_owned() + &(formula + after).replace('\n', &format!("\n{later}"));
        let text = text.replace('\n', ending);
        prop_assume!(formulas(&text).len() == 1);
        let mut open = Open::new(&text, 0);
        let mut has_breaks = true;
        for (at, typed) in keys {
            let tex = open.tex.clone();
            if let Some(typed) = typed {
                // Enter, and then a text.
                let ends: Vec<usize> = (0..=tex.len()).filter(|&at| tex.is_char_boundary(at)).collect();
                let at = ends[((ends.len() - 1) as f64 * at) as usize];
                let mut new = tex;
                new.insert(at, '\n');
                let is_written = open.write(&new, at + 1) == Some(true);
                if !is_written && [at, at + 1].iter().any(|&at| is_below_marker(&new[..at])) {
                    return Ok(());
                }
                prop_assert!(is_written, "a line in {:?}", open.text);
                for char in typed.chars() {
                    let (mut new, at) = (open.tex.clone(), open.caret);
                    new.insert(at, char);
                    let is_written = open.write(&new, at + char.len_utf8()) == Some(true);
                    let end = at + char.len_utf8();
                    if !is_written && (is_below_marker(&new[..at]) || is_above_twin(&new, end)) {
                        return Ok(());
                    }
                    prop_assert!(is_written, "{new:?} in {:?}", open.text);
                }
            } else {
                // All of a line goes, but its line break stays.
                let count = tex.split('\n').count();
                let line = ((count - 1) as f64 * at) as usize;
                let mut lines: Vec<&str> = tex.split('\n').collect();
                lines[line] = "";
                let left = lines.join("\n");
                let written = open.write(&left, 0);
                if left.trim().is_empty() {
                    prop_assert!(written.is_none());
                    return Ok(());
                }
                if written == Some(false) && is_below_marker(&lines[..=line].join("\n")) {
                    return Ok(());
                }
                prop_assert!(written == Some(true), "{left:?} in {:?}", open.text);
            }
            prop_assert_eq!(formulas(&open.text).len(), 1, "{:?}", open.text);
            // A single `\` at the end waits.
            let all = |tex: &str| letters(tex).trim_end_matches('\\').to_owned();
            prop_assert_eq!(all(&open.now()), all(&open.tex), "{:?}", open.text);
            // Once the text is one line, nothing says how the next one is to end.
            has_breaks &= open.text.contains(['\r', '\n']);
            if has_breaks {
                prop_assert_eq!(dominant(&open.text), dominant(&text), "{:?}", open.text);
            }
        }
    }
}
