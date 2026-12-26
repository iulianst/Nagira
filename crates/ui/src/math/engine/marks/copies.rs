//! The copies of the TeX of an open formula: the one that is drawn, and the one with a mark around each part.
//!
//! A mark is a color with the number of the part. It goes around the scripts of the part too, since a power or a limit
//! has its place by what the engine knows of its base.

use std::fmt::Write;
use std::{iter, mem};

use nagira_markdown::tex::{BoxId, BoxName, Part, PartId, PartKind, Tex, TexBox};
use ratex_font::{get_math_symbol, get_text_symbol};
use ratex_parser::macro_expander::{MacroDefinition, MacroExpander};
use ratex_parser::parse_node::Mode;
use ratex_parser::{ParseNode, Parser};

/// Stands in an empty box.
const SQUARE: &str = r"\square";

/// Stands in an empty box with text, and at both ends of a box that has only space, in the marked copy. It cannot be
/// seen, and says where the box is. The copy that is drawn is without it, since the engine makes room for it beside or
/// above the formula.
const POINT: &str = r"\rule{0em}{0em}";

/// The commands that give their letters another font, which the engine does only without a mark between.
const FONTS: &str = r"
    \mathbb \mathbf \mathcal \mathfrak \mathit \mathnormal \mathrm \mathscr \mathsf \mathsfit \mathtt \Bbb \bold \frak \bm
    \boldsymbol \emph \textbf \textit \textmd \textnormal \textrm \textsf \texttt \textup";

/// The switches that do the same for all that follows.
const FONT_SWITCHES: [&str; 6] = [r"\bf", r"\cal", r"\it", r"\rm", r"\sf", r"\tt"];

/// The commands that ask whether there is one letter in their box, or what kind of sign its first one is.
const LOOK_INSIDE: [&str; 6] = [
    r"\bcancel",
    r"\cancel",
    r"\pmb",
    r"\slashed",
    r"\sout",
    r"\xcancel",
];

/// The commands with boxes that can have their scripts above and below. The engine does not see that behind a mark.
const WITH_LIMITS: [&str; 6] = [
    r"\mathop",
    r"\operatorname",
    r"\overbrace",
    r"\overbracket",
    r"\underbrace",
    r"\underbracket",
];

/// The dots that the engine chooses by what is behind them. That is the end of the mark in the marked copy.
const DOTS: [&str; 7] = [
    r"\dots", r"\cdots", r"\dotsb", r"\dotsc", r"\dotsi", r"\dotsm", r"\dotso",
];

pub(super) struct Copies {
    /// The TeX with a square in each empty box.
    pub(super) drawn: String,
    /// The same with a mark around each part.
    pub(super) marked: String,
    /// Where the empty boxes with text are in `drawn`.
    points: Vec<usize>,
    /// What is drawn in the mark of another part.
    pub(super) shared: Vec<Shared>,
    /// Whether the order in `shared` is known.
    pub(super) is_sure: bool,
}

impl Copies {
    /// What is drawn, with a point in each empty box with text. `None` if there is no such box.
    pub(super) fn with_points(&self) -> Option<String> {
        let last = *self.points.last()?;
        let mut tex = String::with_capacity(self.drawn.len() + self.points.len() * POINT.len());
        let mut from = 0;
        for &at in &self.points {
            tex += &self.drawn[from..at];
            tex += POINT;
            from = at;
        }
        Some(tex + &self.drawn[last..])
    }
}

/// What stands in the mark of another part, in the order in which the engine draws it.
pub(super) struct Shared {
    pub(super) mark: u32,
    pub(super) of: Sharers,
}

pub(super) enum Sharers {
    /// So many `'` at the end, which are of the scripts with this mark.
    Primes(u32, usize),
    /// The marks that these signs would have.
    Signs(Vec<u32>),
}

/// The number of the mark for a part. The number 0 is for what has no mark around it.
pub(super) fn mark_of_part(id: PartId) -> u32 {
    id.index() as u32 + 1
}

/// The number of the mark for the box with the number `index`: for its square, or for signs in it without their own.
pub(super) fn mark_of_box(read: &Tex, index: usize) -> u32 {
    (read.parts().len() + index) as u32 + 1
}

/// Which parts of a box get marks of their own.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Marks {
    All,
    /// Not the letters, and no braces and scripts around them.
    NoLetters,
    /// All but single signs, whose letters are upright in the name of a function.
    NoSigns,
    /// All but a sign at the start, for what is in `LOOK_INSIDE`.
    NoFirstSign,
}

pub(super) fn copies(tex: &str, read: &Tex) -> Copies {
    let mut writer = Writer {
        tex,
        read,
        at: 0,
        copies: Copies {
            drawn: String::with_capacity(tex.len()),
            marked: String::with_capacity(tex.len() * 8),
            points: Vec::new(),
            shared: Vec::new(),
            is_sure: true,
        },
        signs: Vec::new(),
    };
    writer.write_box(all(read), Marks::All, false);
    let signs = mem::take(&mut writer.signs);
    writer.share(0, Sharers::Signs(signs));
    writer.copies
}

/// The box that has all.
fn all(read: &Tex) -> BoxId {
    read.places().next().expect("a box has a place").within
}

struct Writer<'a> {
    tex: &'a str,
    read: &'a Tex,
    /// How much of the TeX is copied.
    at: usize,
    copies: Copies,
    /// The marks that the signs without one in the innermost mark would have.
    signs: Vec<u32>,
}

impl<'a> Writer<'a> {
    fn own_tex(&self, part: &Part) -> &'a str {
        &self.tex[part.range.start as usize..part.range.end as usize]
    }

    /// Copies what is up to `end` to both.
    fn copy_to(&mut self, end: u32) {
        let end = end as usize;
        let tex = &self.tex[self.at..end];
        self.copies.drawn += tex;
        self.copies.marked += tex;
        self.at = end;
    }

    fn share(&mut self, mark: u32, of: Sharers) {
        self.copies.shared.push(Shared { mark, of });
    }

    fn open_mark(&mut self, mark: u32) {
        // A `String` takes whatever is written to it.
        let _ = write!(self.copies.marked, r"\htmlStyle{{color:#{mark:06x}}}{{");
    }

    /// `is_behind_sign` says that the engine has a sign right before this box, which takes the scripts at its start.
    fn write_box(&mut self, id: BoxId, marks: Marks, is_behind_sign: bool) {
        let within = &self.read.boxes()[id.index()];
        self.copy_to(within.range.start);
        if within.is_bare {
            self.copies.marked.push('{');
        }
        let first = self.first_seen(within);
        if first.is_none() && within.is_text {
            self.copies.points.push(self.copies.drawn.len());
            self.write_point(id);
        } else if first.is_none() {
            self.write_square(id, marks);
        }
        let part = |id: &PartId| &self.read.parts()[id.index()];
        // The one that has all has its place anyway. And a `\widehat` counts what is in its group.
        let has_only_space =
            !matches!(within.name, BoxName::All | BoxName::Group) && self.has_only_space(within);
        if has_only_space {
            self.write_point(id);
        }
        let mut marks = marks;
        // The signs before the mark of this box, if it has one. It is for signs without their own: the mark around the
        // box can be that of a letter or a bracket, which is drawn too.
        let mut around = None;
        let mut own = within.parts.iter().map(|id| self.own_tex(part(id)));
        let is_inner = marks == Marks::All && within.name != BoxName::All;
        if is_inner && own.any(|own| own == r"\colon") {
            around = Some(self.open_shared(id));
        }
        let mut parts = &within.parts[..];
        while let Some(next) = parts.first() {
            let length = if marks == Marks::NoLetters && self.stays_in_a_font(part(next)) {
                1
            } else {
                self.length_of_run(parts)
            };
            let (run, rest) = parts.split_at(length);
            // Behind the first switch the font is known.
            let is_switch =
                marks != Marks::NoLetters && FONT_SWITCHES.contains(&self.own_tex(part(next)));
            if is_switch && around.is_none() {
                self.copy_to(part(next).range.start);
                around = Some(self.open_shared(id));
            }
            self.write_run(run, marks, Some(*next) == first, is_behind_sign);
            parts = rest;
            if is_switch {
                marks = Marks::NoLetters;
            }
        }
        self.copy_to(within.range.end);
        if has_only_space {
            self.write_point(id);
        }
        if let Some(around) = around {
            self.copies.marked.push('}');
            let signs = mem::replace(&mut self.signs, around);
            self.share(mark_of_box(self.read, id.index()), Sharers::Signs(signs));
        }
        if within.is_bare {
            self.copies.marked.push('}');
        }
    }

    /// The first part of a box that is no blank or comment.
    fn first_seen(&self, within: &TexBox) -> Option<PartId> {
        let is_seen = |id: &&PartId| !self.read.is_hidden(&self.read.parts()[id.index()]);
        within.parts.iter().find(is_seen).copied()
    }

    /// Whether nothing is drawn in a box that is not empty, also with braces around the space.
    fn has_only_space(&self, within: &TexBox) -> bool {
        let is_space = |id: &PartId| {
            let part = &self.read.parts()[id.index()];
            let is_group = self.own_tex(part).starts_with('{');
            let mut boxes = part.boxes.iter().map(|id| &self.read.boxes()[id.index()]);
            matches!(part.kind, PartKind::Space | PartKind::Switch)
                || is_group && boxes.all(|within| self.has_only_space(within))
        };
        self.first_seen(within).is_some() && within.parts.iter().all(is_space)
    }

    /// Writes a point with the mark of the box `id` to the marked copy.
    fn write_point(&mut self, id: BoxId) {
        self.open_mark(mark_of_box(self.read, id.index()));
        self.copies.marked += POINT;
        self.copies.marked.push('}');
    }

    /// Opens the mark of the box `id` for the signs in it that have none of their own. The result are those before it.
    fn open_shared(&mut self, id: BoxId) -> Vec<u32> {
        self.open_mark(mark_of_box(self.read, id.index()));
        mem::take(&mut self.signs)
    }

    fn write_square(&mut self, id: BoxId, marks: Marks) {
        let mark = mark_of_box(self.read, id.index());
        self.copies.drawn += SQUARE;
        if marks == Marks::All {
            self.open_mark(mark);
        }
        self.copies.marked += SQUARE;
        if marks == Marks::All {
            self.copies.marked.push('}');
        } else {
            self.signs.push(mark);
        }
    }

    /// How many of `parts` the first one is with its scripts.
    fn length_of_run(&self, parts: &[PartId]) -> usize {
        let part = |id: &PartId| &self.read.parts()[id.index()];
        if matches!(
            part(&parts[0]).kind,
            PartKind::Space | PartKind::Switch | PartKind::Scripts
        ) {
            return 1;
        }
        let next = parts[1..]
            .iter()
            .position(|id| !self.read.is_hidden(part(id)));
        match next {
            Some(next) if part(&parts[next + 1]).kind == PartKind::Scripts => next + 2,
            _ => 1,
        }
    }

    /// Writes a part with its scripts, if it has some.
    fn write_run(&mut self, run: &[PartId], marks: Marks, is_first: bool, is_behind_sign: bool) {
        let id = run[0];
        let part = &self.read.parts()[id.index()];
        let has_scripts = run.len() > 1;
        let can_start = marks == Marks::All && !is_behind_sign;
        let has_mark = match part.kind {
            PartKind::Space | PartKind::Switch => false,
            PartKind::Scripts => can_start && is_first,
            _ => has_own_mark(self.own_tex(part), part.kind, marks, has_scripts, is_first),
        };
        if !has_mark {
            if part.kind == PartKind::Sign {
                self.signs.push(mark_of_part(id));
            }
            for &id in run {
                self.write_part(id, marks, false);
            }
            return;
        }
        let mark = mark_of_part(id);
        let around = mem::take(&mut self.signs);
        self.open_mark(mark);
        for &id in run {
            self.write_part(id, Marks::All, true);
        }
        self.copies.marked.push('}');
        let signs = mem::replace(&mut self.signs, around);
        if has_scripts {
            let last = run[run.len() - 1];
            let primes = self.primes(&self.read.parts()[last.index()]);
            self.share(mark, Sharers::Primes(mark_of_part(last), primes));
        }
        self.share(mark, Sharers::Signs(signs));
    }

    /// How many `'` these scripts have.
    fn primes(&self, scripts: &Part) -> usize {
        let mut from = scripts.range.start as usize;
        let mut count = 0;
        for id in &scripts.boxes {
            let range = self.read.boxes()[id.index()].range;
            count += self.tex[from..range.start as usize].matches('\'').count();
            from = range.end as usize;
        }
        count
            + self.tex[from..scripts.range.end as usize]
                .matches('\'')
                .count()
    }

    /// Writes a part. `marks` are those of the box that it is in, and `has_mark` says whether it is in one of its own or
    /// of its base.
    fn write_part(&mut self, id: PartId, marks: Marks, has_mark: bool) {
        let part = &self.read.parts()[id.index()];
        let own = self.own_tex(part);
        if DOTS.contains(&own) {
            self.copies.drawn += own;
            self.copies.marked += &dots(&self.tex[part.range.start as usize..], own);
            self.at = part.range.end as usize;
            return;
        }
        if self.copies.marked.ends_with('}') && self.read.is_hidden(part) {
            // In a text, the blanks behind the name of a command could be seen behind its mark.
            self.copies.drawn += own;
            self.at = part.range.end as usize;
            return;
        }
        self.copy_to(part.range.start);
        let around = mem::take(&mut self.signs);
        let mut of_boxes = Vec::new();
        let is_mod = [r"\mod", r"\pmod", r"\pod"].contains(&command(own));
        for (index, &id) in part.boxes.iter().enumerate() {
            let within = &self.read.boxes()[id.index()];
            let is_behind_sign = is_mod || within.name == BoxName::Brackets && index > 0;
            self.write_box(id, self.marks_in(part, within, marks), is_behind_sign);
            let signs = mem::take(&mut self.signs);
            if within.name == BoxName::Power {
                // The engine draws it before an index, also where it is behind it.
                of_boxes.insert(0, signs);
            } else if !signs.is_empty() {
                of_boxes.push(signs);
            }
        }
        self.signs = around;
        if part.kind == PartKind::Scripts {
            if !has_mark {
                let primes = iter::repeat_n(mark_of_part(id), self.primes(part));
                self.signs.extend(primes);
            }
        } else if of_boxes.len() > 1 {
            // Which of them the engine draws first is not known.
            self.copies.is_sure = false;
        }
        if command(own) == r"\slashed" {
            // The engine draws its stroke first, as a letter.
            self.signs.push(mark_of_part(id));
        }
        self.signs.extend(of_boxes.into_iter().flatten());
        self.copy_to(part.range.end);
    }

    /// The marks in the box `within` of `part`. `marks` are those of the box that the part is in.
    fn marks_in(&self, part: &Part, within: &TexBox, marks: Marks) -> Marks {
        let own = self.own_tex(part);
        let is_group = own.starts_with('{') || part.kind == PartKind::Scripts;
        match command(own) {
            _ if marks == Marks::NoLetters && is_group => Marks::NoLetters,
            _ if marks == Marks::NoFirstSign && own.starts_with('{') => Marks::NoFirstSign,
            r"\operatorname" => Marks::NoSigns,
            name if LOOK_INSIDE.contains(&name) => Marks::NoFirstSign,
            r"\overset" | r"\underset" if within.name == BoxName::Group => Marks::NoFirstSign,
            name if is_font(name) => Marks::NoLetters,
            _ => Marks::All,
        }
    }

    /// Whether `part` can have a mark without its scripts. These get the font around it, and it does not.
    fn stays_in_a_font(&self, part: &Part) -> bool {
        let own = self.own_tex(part);
        let command = command(own);
        match part.kind {
            PartKind::Sign => !is_letter(own),
            PartKind::Built => !command.is_empty() && !WITH_LIMITS.contains(&command),
            _ => false,
        }
    }
}

/// Whether the part with the TeX `own`, a sign or a command, gets a mark of its own in a box with `marks`.
fn has_own_mark(
    own: &str,
    kind: PartKind,
    marks: Marks,
    has_scripts: bool,
    is_first: bool,
) -> bool {
    // The room beside a `\colon` depends on what is next to it.
    if own == r"\colon" || is_only_color(own) {
        return false;
    }
    let is_sign = kind == PartKind::Sign;
    // The name of a function and a letter with an accent are the same in any font, and are no single letter.
    let is_word = || is_sign && !is_letter(own);
    match marks {
        Marks::All => true,
        Marks::NoLetters if is_sign => is_word(),
        // The place of an index depends on the letter before it, also where that has a font of its own.
        Marks::NoLetters => !own.starts_with('{') && !is_font(command(own)),
        Marks::NoSigns => !is_sign || has_scripts || is_word(),
        Marks::NoFirstSign => {
            has_scripts || !is_first || !(is_sign || own.starts_with('{')) || is_word()
        }
    }
}

fn is_font(command: &str) -> bool {
    FONTS.split_ascii_whitespace().any(|font| font == command)
}

/// Whether the engine draws the sign `own` as one letter, in the font around it.
fn is_letter(own: &str) -> bool {
    use ParseNode::{Atom, MathOrd, TextOrd};
    let is_ascii = own.is_ascii() && !own.starts_with('\\');
    let is_symbol = |name| get_math_symbol(name).is_some() || get_text_symbol(name).is_some();
    // A `\sum\limits` is the letter of the `\sum`.
    if is_ascii || is_symbol(own) || is_symbol(command(own)) {
        return true;
    }
    // A command can be another name for a letter. Of an `é` the accent is drawn by itself.
    let nodes = Parser::new(own).parse().unwrap_or_default();
    matches!(nodes[..], [Atom { .. } | MathOrd { .. } | TextOrd { .. }])
}

/// Whether `own` is a `\color{red}` without anything in braces behind it, which is like a switch.
fn is_only_color(own: &str) -> bool {
    command(own) == r"\color" && own.find('}') == Some(own.len() - 1)
}

/// The command at the start of `tex`, or nothing.
fn command(tex: &str) -> &str {
    let Some(name) = tex.strip_prefix('\\') else {
        return "";
    };
    let is_other = |sign: char| !sign.is_ascii_alphabetic() && sign != '@';
    &tex[..=name.find(is_other).unwrap_or(name.len())]
}

/// What the engine makes of the dots `name` at the start of `tex`, before what is behind them.
fn dots(tex: &str, name: &str) -> String {
    let mut gullet = MacroExpander::new(tex, Mode::Math);
    gullet.pop_token();
    let mut waiting = vec![name.to_owned()];
    let mut made = String::new();
    while let Some(name) = waiting.pop() {
        if !DOTS.contains(&&*name) {
            made += &name;
            continue;
        }
        match gullet.get_macro(&name).cloned() {
            Some(MacroDefinition::Function(run)) => {
                let Ok(tokens) = run(&mut gullet) else {
                    return made + &name;
                };
                // The first one is at the end.
                waiting.extend(tokens.into_iter().map(|token| token.text));
            }
            Some(MacroDefinition::Text(text)) => {
                let names = text.rsplit('\\').filter(|name| !name.is_empty());
                waiting.extend(names.map(|name| format!("\\{name}")));
            }
            _ => made += &name,
        }
    }
    made
}
