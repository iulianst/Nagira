//! Whether all else stays what it was for the engine when a fraction or a script is built.

use std::slice;

use nagira_core::ByteRange;
use nagira_markdown::tex::{
    BoxName, Place, Script, Tex, TexEdited, commands, fraction, insert, script,
};
use proptest::prelude::*;
use ratex_font::get_math_symbol;
use ratex_parser::parse_node::AtomFamily;
use ratex_parser::{ParseNode, parse};

use super::scripts::with_arguments;
use crate::math::engine;

/// Stands in the empty box that is new, to find it again. No formula of the tests has it.
const NEW: &str = "ω";

/// Whether one of `nodes` stands between two sides, or opens something: what a fraction does not go beyond.
fn ends_fraction(nodes: &[ParseNode]) -> bool {
    let ends = |mclass: &str| matches!(mclass, "mop" | "mbin" | "mrel" | "mopen" | "mpunct");
    nodes.iter().any(|node| match node {
        ParseNode::Atom { family, .. } => !matches!(family, AtomFamily::Close | AtomFamily::Inner),
        ParseNode::Op {
            limits,
            symbol,
            name,
            ..
        } => *limits || *symbol || name.is_none(),
        ParseNode::OperatorName {
            limits,
            always_handle_sup_sub,
            ..
        } => *limits || *always_handle_sup_sub,
        ParseNode::MClass { mclass, .. } | ParseNode::DelimSizing { mclass, .. } => ends(mclass),
        ParseNode::SupSub {
            base: Some(base), ..
        } => ends_fraction(slice::from_ref(base)),
        ParseNode::HtmlMathMl { html: body, .. } => ends_fraction(body),
        ParseNode::XArrow { .. } => true,
        ParseNode::Enclose { label, .. } => label == r"\centernot",
        _ => false,
    })
}

/// The place at the end of `tex`.
fn end_of(read: &Tex) -> Place {
    read.places().last().expect("a place")
}

#[test]
fn a_fraction_ends_where_the_engine_has_an_operator() {
    // These are for all that follows, or wide enough to part two terms. A `\mod` is an operator that the engine puts
    // together from letters. And a bracket or a line without its other one opens something.
    let others = r"
        \displaystyle \textstyle \scriptstyle \scriptscriptstyle \bf \cal \footnotesize \Huge \huge \it \LARGE \Large
        \large \normalsize \rm \scriptsize \sf \sixptsize \small \tiny \tt \color \quad \qquad \enskip \enspace \hfill
        \hspace \hskip \kern \mkern \mskip \allowbreak \nobreak \nonumber \notag \mod | \| \vert
        \Vert";
    let others: Vec<_> = others.split_ascii_whitespace().collect();
    // So the brackets of `\big` and its like, which `with_arguments` gives a `(`. One of `\bigr` closes.
    let is_other = |name: &str, sign: &str| {
        others.contains(&name) || sign.ends_with('(') && !name.ends_with('r')
    };
    let names = commands().map(|(name, count)| (name.to_owned(), with_arguments(name, count)));
    let signs = ('!'..='\u{d7ff}').map(String::from);
    let signs = signs.filter(|sign| get_math_symbol(sign).is_some());
    let more = [
        r"\overset{!}{=}",
        r"\pmb{a+b}",
        r"\bm{a+b}",
        r"\operatorname*{m}",
        r"\sin\limits",
        r"\operatorname{m}\limits",
        r"\left(+\right)",
        r"\bigl|",
        r"\bigm|",
        r"\bigr|",
        r"\bigr[",
        "{+}",
        r"\text{+}",
        r"\begin{matrix}+\end{matrix}",
        // Signs of the system's fonts.
        "¢",
        "€",
        "₿",
        "‰",
        "″",
        "℃",
        "™",
    ];
    let signs = signs.chain(more.map(str::to_owned));
    let mut count = 0;
    for (name, sign) in names.chain(signs.map(|sign| (sign.clone(), sign))) {
        let tex = format!("2{sign}");
        let (Some(read), Ok(nodes)) = (Tex::read(&tex), parse(&sign)) else {
            continue;
        };
        if nodes.is_empty() {
            // A comment.
            continue;
        }
        let edited = fraction(&tex, &read, end_of(&read)).expect("a fraction can be there");
        let after = edited.made.apply(&tex).expect("the edit fits");
        let expected = if is_other(&name, &sign) || ends_fraction(&nodes) {
            format!(r"{tex}\frac{{}}{{}}")
        } else {
            format!(r"\frac{{{tex}}}{{}}")
        };
        assert_eq!(after, expected, "{nodes:?}");
        count += 1;
    }
    assert!(count > 1_300, "only {count} are read");
}

/// Where the bracket at `start` of the text `nodes` is closed. Those within quotes do not count.
fn closing(nodes: &str, start: usize) -> usize {
    let (mut depth, mut is_quoted, mut is_escaped) = (0, false, false);
    for (index, sign) in nodes[start..].char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match sign {
            '\\' => is_escaped = true,
            '"' => is_quoted = !is_quoted,
            '{' | '[' | '(' if !is_quoted => depth += 1,
            '}' | ']' | ')' if !is_quoted => {
                depth -= 1;
                if depth == 0 {
                    return start + index;
                }
            }
            _ => {}
        }
    }
    panic!("a bracket is not closed: {}", &nodes[start..]);
}

/// How the engine reads `tex`, without the bytes that all is at. `None` if it cannot.
pub(super) fn nodes(tex: &str) -> Option<String> {
    Some(without_places(format!("{:?}", engine::parse(tex).ok()?)))
}

/// `nodes` as text, without the bytes that all is at.
pub(super) fn without_places(mut nodes: String) -> String {
    while let Some(start) = nodes.find("Some(SourceLocation") {
        let end = closing(&nodes, start + 4);
        nodes.replace_range(start..=end, "None");
    }
    // What is behind some dots decides which ones they are and how much room is beside them. An operator knows whether it
    // has scripts, and an `\overset` how much room its last box needs.
    let same = [
        (r"\\ldots", "dots"),
        (r"\\@cdots", "dots"),
        (r"\\cdots", "dots"),
        ("parent_is_sup_sub: true", "parent_is_sup_sub: false"),
        ("is_character_box: true", "is_character_box: false"),
        ("mclass: \"mrel\"", "mclass: \"mord\""),
        ("mclass: \"mbin\"", "mclass: \"mord\""),
    ];
    let same = same.into_iter();
    let mut nodes = same.fold(nodes, |nodes, (from, to)| nodes.replace(from, to));
    for width in ["3.0", "-3.0"] {
        let space = format!(
            "Kern {{ mode: Math, dimension: Measurement {{ number: {width}, unit: \"mu\" }}, loc: None }}"
        );
        nodes = nodes.replace(&space, "");
    }
    nodes
}

/// `nodes` without groups, and without scripts that have nothing in them. A script still says what it is of.
pub(super) fn flat(mut nodes: String) -> String {
    const GROUP: &str = "OrdGroup { mode: Math, body: ";
    const NOTHING: &str = ", sup: None, sub: None, loc: None }";
    const SCRIPTS: &str = "SupSub { mode: Math, base: ";
    while let Some(start) = nodes.find(GROUP) {
        let end = closing(&nodes, start + "OrdGroup ".len());
        let body = start + GROUP.len();
        let body = nodes[body + 1..closing(&nodes, body)].to_owned();
        nodes.replace_range(start..=end, &body);
    }
    loop {
        // The commas of what is gone go too.
        for (from, to) in [(", , ", ", "), ("(, ", "("), (", )", ")")] {
            while nodes.contains(from) {
                nodes = nodes.replace(from, to);
            }
        }
        // In an empty `\mod{}`, a power behind it is of a space, and then of what is put in.
        nodes = nodes.replace("base: Some()", "base: None");
        nodes = nodes.replace("sup: Some()", "sup: None");
        nodes = nodes.replace("sub: Some()", "sub: None");
        let Some(end) = nodes.find(NOTHING) else {
            break;
        };
        let mut starts = nodes[..end].rmatch_indices(SCRIPTS).map(|(start, _)| start);
        let start = starts.find(|start| closing(&nodes, start + "SupSub ".len()) > end);
        let start = start.expect("scripts");
        let base = nodes[start + SCRIPTS.len()..end].strip_prefix("Some(");
        let base = base.map_or("", |base| &base[..base.len() - 1]).to_owned();
        nodes.replace_range(start..end + NOTHING.len(), &base);
    }
    nodes.replace(", ", "")
}

/// `nodes` with what is in the numerator in place of the new fraction, which has `NEW` in one of its boxes. `None` if a
/// script is of the fraction that was of something in it.
fn without_fraction(mut nodes: String) -> Option<String> {
    let new = nodes.find(NEW).expect("the new box");
    let mut starts = nodes[..new]
        .rmatch_indices("GenFrac {")
        .map(|(start, _)| start);
    let start = starts.find(|&start| closing(&nodes, start + "GenFrac ".len()) > new);
    let start = start.expect("the new fraction");
    let end = closing(&nodes, start + "GenFrac ".len());
    let numerator = start + nodes[start..].find("body: [").expect("a numerator") + "body: ".len();
    let mut content = nodes[numerator + 1..closing(&nodes, numerator)].to_owned();
    if content.contains(NEW) {
        content.clear();
    }
    if let Some(before) = nodes[..start].strip_suffix("base: Some(") {
        if !content.is_empty() {
            return None;
        }
        let start = before.len() + "base: ".len();
        nodes.replace_range(start..=end + 1, "None");
    } else {
        nodes.replace_range(start..=end, &content);
    }
    Some(nodes)
}

fn without_new(nodes: &str) -> String {
    let start = nodes[..nodes.find(NEW).expect("the new box")].rfind("MathOrd {");
    let start = start.expect("the new sign");
    let end = closing(nodes, start + "MathOrd ".len());
    format!("{}{}", &nodes[..start], &nodes[end + 1..])
}

/// What is built, and for a fraction around a selection the numbers of its parts.
#[derive(Clone, Copy, Debug)]
enum Build {
    Fraction,
    Script(Script),
    Around(usize, usize),
}

fn built(tex: &str, read: &Tex, place: Place, build: Build) -> Option<TexEdited> {
    match build {
        Build::Fraction => fraction(tex, read, place),
        Build::Script(kind) => script(tex, read, place, kind),
        Build::Around(first, last) => {
            let parts = &read.boxes()[place.within.index()].parts;
            let count = parts.len().max(1);
            let (first, last) = (first % count, last % count);
            let range = |index: usize| read.parts()[parts[index].index()].range;
            let selected = (!parts.is_empty())
                .then(|| ByteRange::new(range(first.min(last)).start, range(first.max(last)).end));
            insert(tex, read, place, selected, r"\frac{¦}{¦}")
        }
    }
}

/// Builds at a place of `tex`, and compares what the engine reads then. Says whether something was built.
fn check(tex: &str, place: usize, build: Build) -> Result<bool, String> {
    let (Some(read), Some(before)) = (Tex::read(tex), nodes(tex)) else {
        return Ok(false);
    };
    let places: Vec<_> = read.places().collect();
    let place = places[place % places.len()];
    let edited = built(tex, &read, place, build);
    let is_text = read.boxes()[place.within.index()].is_text;
    let Some(edited) = edited.filter(|edited| !is_text && !edited.made.text.is_empty()) else {
        return Ok(false);
    };
    let fail = |what: &str| Err(format!("{tex} {place:?} {build:?}: {what}"));
    let Some(mut after) = edited.made.apply(tex) else {
        return fail("the edit does not fit");
    };
    after.insert_str(edited.place.at as usize, NEW);
    let Some(now) = nodes(&after) else {
        return fail(&format!("{after} cannot be read"));
    };
    let now = match build {
        Build::Script(_) => without_new(&now),
        _ => match without_fraction(now) {
            Some(now) => now,
            None => return fail(&format!("{after}: a script is of the fraction")),
        },
    };
    let (before, now) = (flat(before), flat(now));
    if before != now {
        return fail(&format!("{after}\n{before}\n{now}"));
    }
    Ok(true)
}

const SCRIPTS: [Build; 2] = [Build::Script(Script::Power), Build::Script(Script::Index)];

#[test]
fn all_else_of_the_corpus_stays_what_it_is() {
    let mut count = 0;
    for tex in include_str!("../../corpus.txt").lines() {
        let Some(read) = Tex::read(tex).filter(|_| !tex.starts_with("# ")) else {
            continue;
        };
        let around =
            (0..8).flat_map(|first| (first..8).map(move |last| Build::Around(first, last)));
        for build in around.chain(SCRIPTS).chain([Build::Fraction]) {
            for place in 0..read.places().count() {
                count +=
                    usize::from(check(tex, place, build).unwrap_or_else(|why| panic!("{why}")));
            }
        }
    }
    assert!(count > 10_000, "only {count} are built");
}

/// The engine draws what each button puts in, also with something in its boxes.
#[test]
fn each_template_is_drawn() {
    let templates = r"
        \frac{¦}{¦} ^{¦} _{¦} \sqrt{¦} \sqrt[¦]{¦} \sum_{¦}^{¦} \prod_{¦}^{¦} \int_{¦}^{¦} \lim_{¦} \left(¦\right)
        \left[¦\right] \left\{¦\right\} \left|¦\right| \hat{¦} \bar{¦} \vec{¦} \text{¦}
        \begin{pmatrix}¦&¦\\¦&¦\end{pmatrix} \begin{cases}¦&¦\\¦&¦\end{cases} \begin{aligned}¦&¦\\¦&¦\end{aligned}";
    for template in templates.split_ascii_whitespace() {
        super::drawn(&format!("x{}", template.replace('¦', "a")));
        for content in [
            "a",
            "a+b",
            "[a]",
            "a]b",
            r"x_1^2",
            r"\alpha",
            r"\sum_i i",
            "{a}_{b}",
        ] {
            let tex = format!("x{content}");
            let read = Tex::read(&tex).expect("it is read");
            let selected = ByteRange::new(1, tex.len() as u32);
            let edited = insert(&tex, &read, end_of(&read), Some(selected), template);
            let Some(edited) = edited else {
                assert!(template.contains("text"), "{content} is not in {template}");
                continue;
            };
            super::drawn(&edited.made.apply(&tex).expect("the edit fits"));
        }
    }
    assert_eq!(
        BoxName::All,
        Tex::read("").expect("it is read").boxes()[0].name
    );
}

/// Pieces of formulas. A `#` is some more formula.
const PIECES: &str = r"
    a b 2 + = , ( ) | [ ] - ~ \, \quad \alpha \in \not \not= \sum \sum\limits \int \int\limits \iff \sin \cdots \dots
    \displaystyle \color{red} \color{red}{x} \textcolor{red}{x} {} {#} ^2 _1 ' ^{#} _{#} '^2 ^\alpha ^{} \frac12
    \frac{#}{#} \frac{#}{} \sqrt[#]{#} \sqrt·x \hat·x \hat{#} \mathbf{#} \left(#\middle|#\right) \big( \mod{#} \mod{#}
    \mod{\mod{#}} \pmod{#} \operatorname{#} \operatorname*{#} \overset{#}{#} \underset{#}{=} \overbrace{#} \text{a·b}
    \begin{matrix}a&b\end{matrix} \begin{pmatrix}#&\\·&#\end{pmatrix} \begin{cases}#\\[2pt]&·#\\\end{cases}
    \begin{aligned}a&=#\\&+#\end{aligned} \mathop{#} \mathrel{#} \mathbin·a \bm{#} \xrightarrow[#]{#} \underline{#}";

const BLANKS: [&str; 7] = ["", "", "", "", " ", " % c\n ", "\r\n"];

pub(in crate::math::engine) fn formulas(depth: u32) -> BoxedStrategy<String> {
    let pieces = prop::sample::select(PIECES.split_ascii_whitespace().collect::<Vec<_>>());
    let inner = || match depth.checked_sub(1) {
        Some(depth) => formulas(depth),
        None => Just("c".to_owned()).boxed(),
    };
    let piece = (
        pieces,
        inner(),
        inner(),
        prop::sample::select(BLANKS.to_vec()),
    );
    let piece = piece.prop_map(|(piece, first, second, blank)| {
        let piece = piece.replacen('#', &first, 1).replacen('#', &second, 1);
        let is_name = piece.ends_with(|sign: char| sign.is_ascii_alphabetic());
        piece.replace('·', " ")
            + if is_name && blank.is_empty() {
                " "
            } else {
                blank
            }
    });
    let pieces = prop::collection::vec(piece, 0..6);
    pieces.prop_map(|pieces| pieces.concat()).boxed()
}

fn builds() -> impl Strategy<Value = Build> {
    prop_oneof![
        2 => Just(Build::Fraction),
        2 => prop::sample::select(SCRIPTS.to_vec()),
        3 => any::<(usize, usize)>().prop_map(|(first, last)| Build::Around(first, last)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn all_else_stays_what_it_is(tex in formulas(2), place in any::<usize>(), build in builds()) {
        if let Err(why) = check(&tex, place, build) {
            prop_assert!(false, "{}", why);
        }
    }
}
