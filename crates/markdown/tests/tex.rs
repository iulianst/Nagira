//! Keys at random places of formulas: only what a key is for changes.

#[path = "tex/build.rs"]
mod build;
#[path = "tex/grid.rs"]
mod grid;

use nagira_core::Replacement;
use nagira_markdown::tex::{
    Deletion, GridEdit, Part, PartId, PartKind, Place, Script, Tex, TexEdited, delete, delete_part,
    fraction, script, type_sign,
};
use proptest::prelude::*;

use self::build::{TEMPLATES, check_part_built, check_put};
use self::grid::{EDITS, check_grid, grids};

/// The formulas that the engine is tested with.
const CORPUS: &str = include_str!("../../ui/src/math/corpus.txt");

/// What is typed, how it is written in a formula, and how in a text.
const SIGNS: [(char, &str, &str); 21] = [
    ('x', "x", "x"),
    ('2', "2", "2"),
    ('+', "+", "+"),
    ('-', "-", "-"),
    ('(', "(", "("),
    ('[', "[", "["),
    (']', "]", "]"),
    ('/', "/", "/"),
    ('*', "*", "*"),
    ('@', "@", "@"),
    ('\'', "'", "'"),
    ('`', "`", "`"),
    ('%', r"\%", r"\%"),
    ('&', r"\&", r"\&"),
    ('{', r"\{", r"\{"),
    ('}', r"\}", r"\}"),
    ('$', r"\$", r"\$"),
    ('~', r"\sim", r"\textasciitilde"),
    ('_', "", r"\_"),
    ('ж', "ж", "ж"),
    (' ', "", " "),
];

/// A key: a sign that is typed, by its number, something that builds, or something that deletes.
#[derive(Clone, Copy, Debug)]
enum Key {
    Sign(usize),
    /// A `/`.
    Fraction,
    /// A `^` or `_`.
    Script(Script),
    /// A template, by its number. The other numbers are of the parts that are selected, if any.
    Put(usize, Option<(usize, usize)>),
    /// Changes the rows or columns.
    Grid(GridEdit),
    Backspace,
    Delete,
    /// Deletes the part with this number.
    Part(usize),
}

/// Something of the TeX that can be seen.
struct Seen {
    /// The part that it is of.
    part: usize,
    signs: String,
}

fn slice(tex: &str, start: u32, end: u32) -> &str {
    &tex[start as usize..end as usize]
}

/// The bytes of a part without its boxes, braces, blanks and comments.
fn own_signs(tex: &str, read: &Tex, part: &Part) -> String {
    let mut own = String::new();
    let mut from = part.range.start;
    for id in &part.boxes {
        let range = read.boxes()[id.index()].range;
        own += slice(tex, from, range.start);
        from = range.end;
    }
    own += slice(tex, from, part.range.end);
    signs_of(&own)
}

/// `own` without braces, blanks and comments.
fn signs_of(own: &str) -> String {
    let mut signs = String::new();
    let mut rest = own.chars();
    while let Some(sign) = rest.next() {
        match sign {
            '%' => while rest.next().is_some_and(|sign| sign != '\n') {},
            '\\' => {
                signs.push(sign);
                signs.extend(rest.next());
            }
            '{' | '}' | ' ' | '\r' | '\n' | '\t' => {}
            _ => signs.push(sign),
        }
    }
    signs
}

/// All that can be seen, in its order. Each `^`, `_` and `'` is by itself.
fn seen(tex: &str, read: &Tex) -> Vec<Seen> {
    let mut seen = Vec::new();
    for (index, part) in read.parts().iter().enumerate() {
        let own = own_signs(tex, read, part);
        let end = Place {
            at: part.range.end,
            within: part.within,
        };
        let mut push = |signs| seen.push(Seen { part: index, signs });
        if part.kind == PartKind::Scripts {
            own.chars().map(String::from).for_each(push);
        } else if !own.is_empty() {
            push(own);
        } else if part.kind == PartKind::Space && read.next(end).is_some() {
            // A blank in a text.
            push(" ".to_owned());
        }
    }
    seen
}

/// The comments, one after the other.
fn comments(tex: &str) -> String {
    let mut comments = String::new();
    let (mut is_name, mut is_comment) = (false, false);
    for sign in tex.chars() {
        is_comment |= sign == '%' && !is_name;
        if is_comment {
            comments.push(sign);
        }
        is_name = sign == '\\' && !is_name;
        is_comment &= sign != '\n';
    }
    comments
}

/// What `more` has that `less` has not, if that is in one place. `None` if they differ in another way.
fn added<'a>(more: &'a [Seen], less: &[Seen]) -> Option<&'a [Seen]> {
    let count = more.len().checked_sub(less.len())?;
    let is_same = |(one, other): (&Seen, &Seen)| one.signs == other.signs;
    let before = more
        .iter()
        .zip(less)
        .take_while(|&pair| is_same(pair))
        .count();
    // With the same sign on both sides the place is not clear, but then it does not matter.
    let mut rest = more[before + count..].iter().zip(&less[before..]);
    rest.all(is_same).then(|| &more[before..before + count])
}

/// The TeX after the edit, read again.
fn made(tex: &str, edited: &TexEdited) -> Result<(String, Tex), String> {
    let after = edited.made.apply(tex).ok_or("it does not fit")?;
    let read = Tex::read(&after).ok_or_else(|| format!("{after:?} is not read"))?;
    if after == tex {
        return Err("nothing changes".to_owned());
    }
    if !read.places().any(|place| place == edited.place) {
        return Err(format!("{:?} is no place in {after:?}", edited.place));
    }
    Ok((after, read))
}

/// Whether a `'` is typed from the start of a power or an index, which begins at `start`, right behind the `'` before
/// it. No place is between both.
fn is_next_prime(tex: &str, start: u32, place: Place, edited: &TexEdited) -> bool {
    let Replacement { range, text } = &edited.made;
    let is_put_in = range.start == range.end && range.end < start && text == "'";
    if place.at != start || edited.place.at != start + 1 || !is_put_in {
        return false;
    }
    let between = signs_of(slice(tex, range.end, start));
    slice(tex, 0, range.end).ends_with('\'') && matches!(between.as_str(), "^" | "_")
}

fn check_typed(tex: &str, read: &Tex, place: Place, sign: usize) -> Result<(), String> {
    let (sign, in_formula, in_text) = SIGNS[sign];
    let within = &read.boxes()[place.within.index()];
    let written = if within.is_text { in_text } else { in_formula };
    let Some(edited) = type_sign(tex, read, place, sign) else {
        return Ok(());
    };
    let (after, now) = made(tex, &edited)?;
    let fail = |what: &str| Err(format!("{after:?}: {what}"));
    let range = edited.made.range;
    let is_in_box = within.range.start <= range.start && range.end <= within.range.end;
    if !is_in_box && !is_next_prime(tex, within.range.start, place, &edited) {
        return fail("the edit is not in the box");
    }
    let (old, new) = (seen(tex, read), seen(&after, &now));
    let is_written = |seen: &Seen| seen.signs == written || sign == ' ' && seen.signs == "~";
    if !added(&new, &old).is_some_and(|added| added.len() == 1 && is_written(&added[0])) {
        return fail("not only the sign is new");
    }
    if comments(tex) != comments(&after) {
        return fail("a comment changed");
    }
    let id = edited.place.within;
    if id != place.within && now.places().filter(|place| place.within == id).count() == 1 {
        // Before a power, the place behind a `'` is the start of the power. An empty one goes before the `'` does.
        return Ok(());
    }
    // Backspace takes it away again, with a second press if it has braces.
    let edited = match delete(&after, &now, edited.place, false) {
        Deletion::Edited(edited) => Some(edited),
        Deletion::Select(part) => delete_part(&after, &now, part),
        Deletion::Nothing => None,
    };
    let Some(edited) = edited else {
        // The `\not` before it goes too, and that can be what kept the parts beside it apart.
        let is_struck = tex[..place.at as usize].trim_end().ends_with(r"\not");
        return if is_struck {
            Ok(())
        } else {
            fail("it does not go again")
        };
    };
    let (back, now) = made(&after, &edited)?;
    let gone = seen(&back, &now);
    // A `\not` goes with the sign that it strikes.
    let is_same = added(&old, &gone).is_some_and(|gone| gone.iter().all(is_stroke));
    if !is_same {
        return Err(format!("{after:?}: {back:?} is left"));
    }
    Ok(())
}

fn is_not(tex: &str, part: &Part) -> bool {
    slice(tex, part.range.start, part.range.end) == r"\not"
}

fn is_stroke(seen: &Seen) -> bool {
    seen.signs == r"\not"
}

fn check_deleted(tex: &str, read: &Tex, place: Place, forward: bool) -> Result<(), String> {
    let edited = match delete(tex, read, place, forward) {
        Deletion::Edited(edited) => edited,
        Deletion::Select(part) => return check_part(tex, read, part),
        Deletion::Nothing => return Ok(()),
    };
    let (after, now) = made(tex, &edited)?;
    let (old, new) = (seen(tex, read), seen(&after, &now));
    let signs = added(&old, &new).map(|gone| gone.iter().filter(|gone| !is_stroke(gone)).count());
    if signs.is_none_or(|count| count > 1) {
        return Err(format!("{after:?}: not only one sign is gone"));
    }
    if comments(tex) != comments(&after) {
        return Err(format!("{after:?}: a comment is gone"));
    }
    Ok(())
}

fn check_part(tex: &str, read: &Tex, id: PartId) -> Result<(), String> {
    let Some(edited) = delete_part(tex, read, id) else {
        return Ok(());
    };
    let (after, now) = made(tex, &edited)?;
    let part = &read.parts()[id.index()];
    let mut left = seen(tex, read);
    let after_it = left.split_off(left.partition_point(|seen| seen.part < id.index()));
    let mut within = read.boxes()[part.within.index()].parts.iter().rev();
    within.find(|&&before| before == id);
    if matches!(
        part.kind,
        PartKind::Sign | PartKind::Built | PartKind::Whole
    ) && !is_not(tex, part)
    {
        // Each `\not` before it would strike what comes next.
        let before = within.map(|before| &read.parts()[before.index()]);
        let mut before =
            before.filter(|part| !own_signs(tex, read, part).is_empty() || !part.boxes.is_empty());
        while before.next().is_some_and(|part| is_not(tex, part)) {
            left.pop();
        }
    }
    let is_in = |seen: &Seen| read.parts()[seen.part].range.start < part.range.end;
    left.extend(after_it.into_iter().skip_while(is_in));
    if !added(&left, &seen(&after, &now)).is_some_and(<[Seen]>::is_empty) {
        return Err(format!("{after:?}: not only the part {part:?} is gone"));
    }
    Ok(())
}

fn check(tex: &str, place: usize, key: Key) -> Result<(), String> {
    let Some(read) = Tex::read(tex) else {
        return Ok(());
    };
    let places: Vec<_> = read.places().collect();
    let place = places[place % places.len()];
    let done = match key {
        Key::Sign(sign) => check_typed(tex, &read, place, sign),
        Key::Fraction | Key::Script(_) => check_part_built(tex, &read, place, key),
        Key::Put(template, selected) => check_put(tex, &read, place, template, selected),
        Key::Grid(edit) => check_grid(tex, &read, place, edit),
        Key::Backspace => check_deleted(tex, &read, place, false),
        Key::Delete => check_deleted(tex, &read, place, true),
        Key::Part(_) if read.parts().is_empty() => Ok(()),
        Key::Part(part) => {
            let is_there = |id: &PartId| id.index() == part % read.parts().len();
            let mut ids = read.boxes().iter().flat_map(|within| &within.parts);
            let id = ids.find(|id| is_there(id)).ok_or("the part is in no box")?;
            check_part(tex, &read, *id)
        }
    };
    done.map_err(|problem| format!("{tex:?} {place:?} {key:?}: {problem}"))
}

fn keys() -> impl Strategy<Value = Key> {
    prop_oneof![
        3 => (0..SIGNS.len()).prop_map(Key::Sign),
        2 => prop::sample::select(EDITS.to_vec()).prop_map(Key::Grid),
        1 => Just(Key::Backspace),
        1 => Just(Key::Delete),
        1 => any::<usize>().prop_map(Key::Part),
        2 => Just(Key::Fraction),
        1 => Just(Key::Script(Script::Power)),
        1 => Just(Key::Script(Script::Index)),
        3 => (0..TEMPLATES.len(), any::<Option<(usize, usize)>>())
            .prop_map(|(template, selected)| Key::Put(template, selected)),
    ]
}

/// Pieces that are right by themselves, so that most formulas of them can be read. A box has more formula for a `#`, or
/// text for a `@`. A `·` is a blank.
const FORMULA_PIECES: &str = r"
    x x 2 + ( ) ] - ' ' ~ \alpha \in \not \not= \sum\limits \cdots \, \big( é ∑ \displaystyle \color{red}
    \color{red}{x} \ce{H2O} \kern{1em} {} {#} {#} ^2 _i ^{#} _{#} ^\alpha ^{} \frac12 \frac{#}{#} \frac{#}{}
    \frac{}{#} \frac{}{} x^\frac{#}{} \sqrt[#]{#} \sqrt[]{#} \sqrt·x \hat·x \hat{#} \mathbf{#} \left(#\middle|#\right)
    \left(#\right] \xrightarrow[#]{#} \mod{#} \pmod·n \operatorname{#} \overset{#}{#} \begin{matrix}a&b\end{matrix}
    \begin{pmatrix}#&#\\·&·\end{pmatrix} \begin{cases}·#·\\[2pt]&#\\\end{cases} \begin{array}{cc}#\\·\\&\end{array}
    \text{@} \text{@} \underline{#} \sum \iff \int\limits \overbrace{#} \underbrace{#} \operatorname*{#} \mod{#}
    \frac{\sum}{} \frac{}{\iff} \frac{\overbrace{#}}{} \frac{\mod{#}}{} \mod{\frac{#}{}} \left(#\middle|\right)
    \left(#\middle|^2\middle|\right)";

const TEXT_PIECES: &str = r"
    a b , · · - - ' ' ` ~ \ss \_ \, \enspace \dots \textbf{@} \textbf{} {@} {} $#$ \'e \'{@} \c·e é \underline{@}";

/// Between the pieces.
const BLANKS: [&str; 10] = ["", "", "", "", " ", "  ", "\n", " % c\n ", "\r\n", "\\\r\n"];

/// Some pieces, with boxes in each other down to `depth`.
fn formulas(is_text: bool, depth: u32) -> BoxedStrategy<String> {
    let pieces = if is_text { TEXT_PIECES } else { FORMULA_PIECES };
    let pieces = prop::sample::select(pieces.split_ascii_whitespace().collect::<Vec<_>>());
    let inner = |is_text| match depth.checked_sub(1) {
        Some(depth) => formulas(is_text, depth),
        None => Just("x".to_owned()).boxed(),
    };
    let blanks = prop::sample::select(BLANKS.to_vec());
    let piece = (pieces, inner(false), inner(false), inner(true), blanks);
    let piece = piece.prop_map(|(piece, first, second, text, blank)| {
        let piece = piece.replacen('#', &first, 1).replacen('#', &second, 1);
        piece.replace('@', &text).replace('·', " ") + blank
    });
    let joined = |pieces: Vec<String>| {
        let mut all = String::new();
        for piece in pieces {
            let name = all.trim_end_matches(|sign: char| sign.is_ascii_alphabetic());
            if name.ends_with('\\') && piece.starts_with(|sign: char| sign.is_ascii_alphabetic()) {
                all.push(' ');
            }
            all += &piece;
        }
        all
    };
    prop::collection::vec(piece, 0..6).prop_map(joined).boxed()
}

#[test]
fn each_key_at_each_place_of_the_corpus() {
    for tex in CORPUS.lines().filter(|line| !line.starts_with("# ")) {
        let Some(read) = Tex::read(tex) else {
            continue;
        };
        let signs = (0..SIGNS.len()).map(Key::Sign);
        let builds = [
            Key::Fraction,
            Key::Script(Script::Power),
            Key::Script(Script::Index),
        ];
        let puts = (0..TEMPLATES.len()).map(|template| Key::Put(template, None));
        let others = [Key::Backspace, Key::Delete].into_iter().chain(builds);
        let grids = EDITS.into_iter().map(Key::Grid);
        for key in signs.chain(others).chain(puts).chain(grids) {
            for place in 0..read.places().count() {
                assert_eq!(check(tex, place, key), Ok(()));
            }
        }
        for part in 0..read.parts().len() {
            assert_eq!(check(tex, 0, Key::Part(part)), Ok(()));
        }
        for place in read.places() {
            assert!(
                type_sign(tex, &read, place, 'x').is_some(),
                "{tex} {place:?}"
            );
            let is_built = fraction(tex, &read, place).is_some()
                && script(tex, &read, place, Script::Power).is_some()
                && script(tex, &read, place, Script::Index).is_some();
            assert!(is_built, "{tex} {place:?}");
            let is_start = place.at == read.boxes()[place.within.index()].range.start;
            let is_nothing = delete(tex, &read, place, false) == Deletion::Nothing;
            assert_eq!(is_nothing, is_start, "{tex} {place:?}");
        }
    }
}

/// Here a sign typed behind the `\not` cannot go again: without both, the index would start with a `{` and end with
/// a `}`.
#[test]
fn each_key_beside_a_stroke_that_has_to_stay() {
    let tex = r"\sqrt[\not{x}x{x}]{}";
    let places = Tex::read(tex).expect("it is read").places().count();
    for place in 0..places {
        for sign in 0..SIGNS.len() {
            assert_eq!(check(tex, place, Key::Sign(sign)), Ok(()));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn only_the_box_changes(tex in formulas(false, 2), place in any::<usize>(), key in keys()) {
        prop_assert_eq!(check(&tex, place, key), Ok(()));
    }

    #[test]
    fn only_a_row_or_column_changes(
        tex in (formulas(false, 0), grids(formulas(false, 1)), formulas(false, 0)),
        place in any::<usize>(),
        edit in prop::sample::select(EDITS.to_vec()),
    ) {
        let tex = [tex.0, " ".to_owned(), tex.1, tex.2].concat();
        prop_assert_eq!(check(&tex, place, Key::Grid(edit)), Ok(()));
    }

    #[test]
    fn keys_in_random_texts_do_not_panic(
        tex in r"[\\{}\[\]^_'$%&~ \r\n\-a-c\PC]{0,12}",
        place in any::<usize>(),
        key in keys(),
    ) {
        prop_assert_eq!(check(&tex, place, key), Ok(()));
    }
}
