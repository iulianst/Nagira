//! Whether a power is still of the same signs after an edit of the parts.

use std::mem;

use nagira_markdown::tex::{Deletion, Place, Tex, commands, delete};
use ratex_parser::{ParseNode, parse};

/// What the last power or index of `tex` is of. `None` if the engine cannot read it.
fn base_of_script(tex: &str) -> Option<ParseNode> {
    let last = parse(tex).ok()?.pop();
    let Some(ParseNode::SupSub { base, .. }) = last else {
        panic!("{tex} does not end with a script");
    };
    Some(*base.unwrap_or_else(|| panic!("the script of {tex:?} is of nothing")))
}

/// Whether the engine puts a script beside `base`, and not over or under it.
fn has_scripts_beside(base: &ParseNode) -> bool {
    match base {
        ParseNode::Op { limits, .. } => !limits,
        ParseNode::OperatorName { .. } | ParseNode::HorizBrace { .. } => false,
        _ => true,
    }
}

/// What is in `nodes`, without braces around all of it, and without the bytes that it is at.
fn contents(mut nodes: Vec<ParseNode>) -> String {
    while let [ParseNode::OrdGroup { body, .. }] = &mut nodes[..] {
        nodes = mem::take(body);
    }
    let nodes = format!("{nodes:?}");
    let without_place = |rest: &str| rest.split_once('}').map_or("", |(_, rest)| rest).to_owned();
    let mut pieces = nodes.split("SourceLocation {");
    let first = pieces.next().map(str::to_owned);
    first.into_iter().chain(pieces.map(without_place)).collect()
}

/// The command `name` with what it takes.
pub(in crate::math::engine) fn with_arguments(name: &str, count: usize) -> String {
    let argument = match name {
        r"\kern" | r"\mkern" | r"\hskip" | r"\mskip" | r"\hspace" | r"\rule" | r"\raisebox" => {
            "{1em}"
        }
        r"\color" | r"\textcolor" | r"\colorbox" | r"\fcolorbox" => "{red}",
        _ if name.to_lowercase().starts_with(r"\big") && count == 1 => "(",
        r"\genfrac" => return format!(r"{name}(){{0pt}}{{1}}{{a}}{{b}}"),
        _ => "{a}",
    };
    name.to_owned() + &argument.repeat(count)
}

/// Takes the empty box of `tex` away that ends `behind` bytes before its end. `None` if the box is not read as one, or
/// has to stay.
fn without_empty_box(tex: &str, behind: usize) -> Option<String> {
    let known = Tex::read(tex)?;
    let at = (tex.len() - behind) as u32;
    let is_box = |place: &Place| {
        let range = known.boxes()[place.within.index()].range;
        range.start == at && range.end == at
    };
    let place = known.places().find(is_box)?;
    match delete(tex, &known, place, false) {
        Deletion::Edited(edited) => edited.made.apply(tex),
        _ => None,
    }
}

/// What comes out of a box has the power behind it, all of it and beside it.
#[test]
fn a_power_stays_where_it_is_when_an_empty_box_goes() {
    let of_commands = commands().map(|(name, count)| with_arguments(name, count));
    let with_limits = commands().map(|(name, count)| with_arguments(name, count) + r"\limits");
    let signs = ('!'..='\u{3ff}').chain('\u{2100}'..='\u{2bff}');
    let signs = signs.filter(|sign| !sign.is_control() && !sign.is_whitespace());
    let mut count = 0;
    for content in of_commands
        .chain(with_limits)
        .chain(signs.map(String::from))
    {
        let Ok(expected) = parse(&content) else {
            continue;
        };
        let expected = contents(expected);
        for script in ["^2", "_1", "'"] {
            for (open, close, end) in [
                (r"\frac{", "}{}", "}"),
                (r"\left(", r"\middle|\right)", r"\right)"),
            ] {
                let tex = format!("{open}{content}{close}{script}");
                let Some(after) = without_empty_box(&tex, (end.to_owned() + script).len()) else {
                    continue;
                };
                let base = base_of_script(&after).expect("the engine reads it again");
                assert!(has_scripts_beside(&base), "{tex}: {after}");
                assert_eq!(contents(vec![base]), expected, "{tex}: {after}");
                count += 1;
            }
        }
    }
    assert!(count > 10_000, "only {count} are read");
}

/// The same for a box in the box of any command.
#[test]
fn a_power_behind_a_command_stays_where_it_is_when_an_empty_box_in_it_goes() {
    let mut count = 0;
    for (name, boxes) in commands().filter(|&(_, boxes)| boxes > 0) {
        let before = with_arguments(name, boxes);
        let Some(before) = before.strip_suffix("{a}") else {
            continue;
        };
        for script in ["^2", "_1", "'"] {
            let tex = format!(r"{before}{{\frac{{p+q}}{{}}}}{script}");
            let Some(after) = without_empty_box(&tex, script.len() + 2) else {
                continue;
            };
            let has_all = |tex: &str| {
                let base = format!("{:?}", base_of_script(tex)?);
                Some(base.contains("\"p\"") && base.contains("\"q\""))
            };
            assert_eq!(has_all(&after), has_all(&tex), "{tex}: {after}");
            count += 1;
        }
    }
    assert!(count > 200, "only {count} are read");
}
