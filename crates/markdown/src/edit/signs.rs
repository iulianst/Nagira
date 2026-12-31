//! Chooses the signs around a formula. There is no list of what breaks one: each form is put into the lines of its block,
//! and it works only if the parser reads the formula there and everything else as before.

mod above;
mod around;
mod tex;

pub(super) use above::above;
pub(super) use around::Around;
pub(super) use tex::{Line, Tex, is_blank_line};

use crate::Signs;
use around::{Lines, without_indents};

/// How a formula can be written.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Form {
    pub signs: Signs,
    pub tex: Tex,
    /// If line breaks became spaces, all of the TeX with these, also what waits.
    pub joined: Option<Tex>,
    /// The TeX with its signs, as the document has it.
    pub source: String,
    /// Where the caret is in `source`.
    pub caret: usize,
}

/// What [`choose`] finds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Choice {
    /// The first form that works.
    Written(Form),
    /// Nothing is left but what waits.
    Empty,
    /// No form works.
    None,
}

/// Which signs to try.
#[derive(Clone, Copy, Debug)]
enum Try {
    /// The ones that the formula had when it was opened.
    First,
    /// One backtick.
    OneTick,
    /// The shortest row of backticks that nothing around has, nor the TeX.
    FreeTicks,
}

/// Which line breaks become spaces.
#[derive(Clone, Copy, Debug)]
enum Joined {
    No,
    /// The one before each line that was edited.
    Before,
    /// These, and the one behind them.
    Around,
}

/// The forms in the order that they are tried in: the signs, whether what waits at the ends is left out, and the line
/// breaks.
const ORDER: [(Try, bool, Joined); 12] = [
    (Try::First, false, Joined::No),
    (Try::First, true, Joined::No),
    (Try::First, false, Joined::Before),
    (Try::First, true, Joined::Before),
    (Try::First, false, Joined::Around),
    (Try::First, true, Joined::Around),
    (Try::OneTick, false, Joined::No),
    (Try::OneTick, false, Joined::Before),
    (Try::OneTick, false, Joined::Around),
    (Try::FreeTicks, false, Joined::No),
    (Try::FreeTicks, false, Joined::Before),
    (Try::FreeTicks, false, Joined::Around),
];

/// The first form of `tex` that works. `padded` is how many backticks are around it now, if they have a space beside them.
pub(super) fn choose(around: &Around<'_>, first: Signs, tex: Tex, padded: Option<u32>) -> Choice {
    let texts = texts(tex, first);
    if texts[1].is_blank() {
        return Choice::Empty;
    }
    let Some(lines) = around.lines() else {
        return Choice::None;
    };
    forms(&lines, first, texts, padded)
        .find(|form| lines.have(form))
        .map_or(Choice::None, Choice::Written)
}

/// The forms of `tex` with all its lines, to try with other signs around the formulas beside it.
pub(super) fn whole_forms(
    around: &Around<'_>,
    first: Signs,
    tex: Tex,
    padded: Option<u32>,
) -> Vec<Form> {
    let Some(lines) = around.lines() else {
        return Vec::new();
    };
    let forms = forms(&lines, first, texts(tex, first), padded);
    forms.filter(|form| form.joined.is_none()).collect()
}

/// `tex`, and `tex` without what waits.
fn texts(tex: Tex, first: Signs) -> [Tex; 2] {
    let tex = tex.without_empty_lines(first);
    let without_waiting = tex.clone().without_waiting(first);
    [tex, without_waiting]
}

/// The forms to try, each one once. `texts` are the TeX and the TeX without what waits.
fn forms<'a>(
    lines: &'a Lines<'_>,
    first: Signs,
    texts: [Tex; 2],
    padded: Option<u32>,
) -> impl Iterator<Item = Form> + 'a {
    let mut tried: Vec<String> = Vec::new();
    // A space that is there now is kept, but with it a line such as `+` can begin a block.
    let all = ORDER
        .into_iter()
        .flat_map(move |form| [(form, padded), (form, None)]);
    all.filter_map(move |((signs, is_short, joined), padded)| {
        let join = |text: &Tex| match joined {
            Joined::No => Some(text.clone()),
            Joined::Before => text.joined(false),
            Joined::Around => text.joined(true),
        };
        let text = &texts[usize::from(is_short)];
        let signs = match signs {
            Try::First => first,
            Try::OneTick => Signs::Ticks(1),
            Try::FreeTicks => Signs::Ticks(free_ticks(lines, text)),
        };
        let mut form = Form::new(signs, join(text)?, padded);
        if !matches!(joined, Joined::No) {
            form.joined = join(&texts[0]);
        }
        let is_new = !tried.contains(&form.source);
        is_new.then(|| {
            tried.push(form.source.clone());
            form
        })
    })
}

/// The length of the shortest row of backticks that neither the lines nor `tex` have.
fn free_ticks(lines: &Lines<'_>, tex: &Tex) -> u32 {
    let mut rows = lines.ticks();
    for line in &tex.lines {
        rows.extend(line.text.split(|c| c != '`').map(str::len));
    }
    // A text has fewer kinds of rows than rows.
    let free = (1..=rows.len() + 1).find(|length| !rows.contains(length));
    free.unwrap_or(1) as u32
}

impl Form {
    /// `tex` within `signs`. A space goes beside backticks where the TeX would lose or change one without, and where
    /// `padded` says that the same signs have one now.
    pub fn new(signs: Signs, tex: Tex, padded: Option<u32>) -> Self {
        let mut inside = String::new();
        let mut caret = 0;
        for (index, line) in tex.lines.iter().enumerate() {
            inside.push_str(&line.start);
            if tex.caret.0 == index {
                caret = inside.len() + tex.caret.1;
            }
            inside.push_str(&line.text);
        }
        let sign = match signs {
            Signs::Dollars => "$$",
            Signs::Dollar | Signs::Ticks(_) => "$",
        };
        let (mut ticks, mut space) = (String::new(), "");
        if let Signs::Ticks(count) = signs {
            ticks = "`".repeat(count as usize);
            // As the formula is read: what the last line starts with is no space at its end.
            let text = without_indents(&tex.text());
            let has = |sign: char| text.starts_with(sign) && text.ends_with(sign);
            let has_tick = text.starts_with('`') || text.ends_with('`');
            // A space on the last line would be one of what that starts with.
            if has_tick || has(' ') || padded == Some(count) && !text.ends_with('\n') {
                space = " ";
            }
        }
        Self {
            signs,
            tex,
            joined: None,
            source: [sign, &ticks, space, &inside, space, &ticks, sign].concat(),
            caret: sign.len() + ticks.len() + space.len() + caret,
        }
    }
}

#[cfg(test)]
mod tests;
