//! Draws a formula: `RaTeX` reads its TeX and says where each letter and line goes, `svg` writes that down as an SVG
//! with the outlines of the `KaTeX` fonts, and Rune turns it into pixels.
//!
//! The TeX is from a document that can be from anywhere. So each step has a limit, and what goes over it is an error.

mod borrowed;
mod marks;
mod svg;
#[cfg(test)]
mod tests;
mod weight;

use std::mem;
use std::sync::LazyLock;

use ratex_layout::{LayoutOptions, layout_with_fallback_metrics, to_display_list, validate_layout};
use ratex_parser::macro_expander::{ConsumedArg, FnMacroHandler, MacroDefinition, MacroExpander};
use ratex_parser::parse_node::{ArrayTag, Mode};
use ratex_parser::unicode_sup_sub::unicode_sub_sup;
use ratex_parser::{ParseError, ParseNode, ParseResult, Parser};
use ratex_types::{DisplayList, MathStyle};
use rune::{SvgRasterOptions, svg_rgba_with_options};

use self::borrowed::Borrowed;
#[cfg_attr(
    not(test),
    expect(unused_imports, reason = "an open formula asks for it")
)]
pub(super) use self::marks::draw_open;
use self::weight::Count;
use super::{Bitmap, Look, MARGIN, Size};

/// How long a formula can be, in bytes.
const MAX_TEX: usize = 16 * 1024;

/// How many digits the number of columns of an `alignat` can have. `RaTeX` makes that many, also when they are empty.
const MAX_COLUMN_DIGITS: usize = 2;

/// How wide and how high a formula can be, in em.
const MAX_EM: f64 = 400.0;

const TOO_LARGE: &str = "the formula is too large";

/// How many letters, lines and shapes a formula can have.
const MAX_ITEMS: usize = 5_000;

/// How many pixels a side a picture can have. Rune draws no larger SVG.
const MAX_SIDE: f32 = 4_096.0;

/// How many pixels a picture can have in all.
const MAX_PIXELS: f32 = 4.0 * 1_024.0 * 1_024.0;

/// Stands in front of each formula. `RaTeX` knows neither command, and a label names what nothing can refer to.
const DEFINITIONS: &str = r"\def\mbox{\text}\def\label#1{}";

/// The signs that `RaTeX` reads in place of a small one of Unicode, such as the 2 for a `²`.
static SIGNS_OF_SMALL_ONES: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let signs = ('\0'..=char::MAX).filter_map(unicode_sub_sup);
    signs.map(|(sign, _)| sign).collect()
});

/// Draws `tex` in the large style or in that of a line of text. An error says why it cannot be drawn.
pub(super) fn draw(tex: &str, is_display: bool, look: Look) -> Result<Bitmap, String> {
    check_length(tex)?;
    let (list, borrowed) = laid_out(tex, is_display)?;
    Ok(painted(&list, &borrowed, look)?.0)
}

fn check_length(tex: &str) -> Result<(), String> {
    if tex.len() > MAX_TEX {
        return Err("the formula is too long".to_owned());
    }
    Ok(())
}

/// Says where each letter and line of `tex` goes, with the letters that are not in the `KaTeX` fonts.
fn laid_out(tex: &str, is_display: bool) -> Result<(DisplayList, Borrowed), String> {
    let mut nodes = read(tex, is_display)?;
    check_weight(weight::count_and_adapt(&mut nodes))?;
    let mut borrowed = Borrowed::default();
    let mut list = lay_out(&nodes, is_display, &borrowed)?;
    borrowed = Borrowed::find(&list)?;
    if !borrowed.is_empty() {
        // Now with the room that these letters take.
        list = lay_out(&nodes, is_display, &borrowed)?;
    }
    Ok((list, borrowed))
}

fn check_weight(count: Count) -> Result<(), String> {
    if count.is_too_much() {
        return Err("the formula has too many pieces".to_owned());
    }
    if count.loses_mark {
        return Err("a letter has a mark that cannot be drawn".to_owned());
    }
    Ok(())
}

/// Draws what is laid out. Also says where the picture begins without its margin, which can be left of the formula.
fn painted(list: &DisplayList, borrowed: &Borrowed, look: Look) -> Result<(Bitmap, f64), String> {
    let (svg, (left, right)) = svg::write(list, look.ink, borrowed)?;
    let size = Size {
        width: (right - left) as f32,
        ascent: list.height as f32,
        descent: list.depth as f32,
    };
    let bitmap = rasterise(&svg, size, f32::from_bits(look.em))?;
    Ok((bitmap, left))
}

/// Parses `tex` after the `DEFINITIONS`, with the environments that `environment` makes of those in it.
fn parse(tex: &str) -> Result<Vec<ParseNode>, String> {
    let tex = format!("{DEFINITIONS}{}", fill_last_cells(tex));
    let mut parser = Parser::new(&tex);
    // As macros, they also get what other macros make, and nothing within a `\verb` or a comment.
    let handlers: [(&str, FnMacroHandler); 7] = [
        (r"\begin", |gullet| {
            environment(gullet, r"\begin").map(|()| Vec::new())
        }),
        (r"\end", |gullet| {
            environment(gullet, r"\end").map(|()| Vec::new())
        }),
        (r"\dots", |gullet| {
            expand_ahead(gullet, r"\dots").map(|()| Vec::new())
        }),
        (r"\bra@ket", |gullet| {
            expand_ahead(gullet, r"\bra@ket").map(|()| Vec::new())
        }),
        (r"\bra@set", |gullet| {
            expand_ahead(gullet, r"\bra@set").map(|()| Vec::new())
        }),
        // `RaTeX` puts the pieces of these in the wrong order. They could also keep a `\begin` that is already expanded.
        (r"\edef", |_| {
            Err(ParseError::msg(r"an \edef cannot be read"))
        }),
        (r"\xdef", |_| {
            Err(ParseError::msg(r"an \xdef cannot be read"))
        }),
    ];
    for (command, handler) in handlers {
        let handler = MacroDefinition::Function(handler);
        parser.gullet.set_macro(command.to_owned(), handler);
    }
    parser.parse().map_err(|err| err.to_string())
}

/// Puts a `{}` in each empty cell before an `\end`. `RaTeX` leaves out a last row that ends with an empty cell, with all
/// that is in the row. Not as a macro for the `&`, as `RaTeX` runs no more than 1000 macros.
fn fill_last_cells(tex: &str) -> String {
    let mut filled = String::with_capacity(tex.len());
    let mut rest = tex;
    let mut is_cell_empty = false;
    while let Some(sign) = rest.chars().next() {
        if is_cell_empty && after_command(rest, r"\end").is_some() {
            filled.push_str("{}");
        }
        let (length, is_blank) = match sign {
            '\\' => command_length(rest),
            '%' => (rest.find('\n').unwrap_or(rest.len()), true),
            _ => (sign.len_utf8(), sign.is_ascii_whitespace()),
        };
        is_cell_empty = sign == '&' || is_cell_empty && is_blank;
        let (piece, after) = rest.split_at(length);
        filled.push_str(piece);
        rest = after;
    }
    filled
}

/// How long the command at the start of `tex` is, and whether it leaves a cell empty. What is in a `\verb`, a label or the
/// address of a link is no TeX, so it goes with the command.
fn command_length(tex: &str) -> (usize, bool) {
    if let Some(after) = after_command(tex, r"\verb") {
        let mut signs = after.strip_prefix('*').unwrap_or(after).chars();
        let end = signs.next().and_then(|quote| {
            let text = signs.as_str();
            Some(&text[text.find(quote)? + quote.len_utf8()..])
        });
        return (tex.len() - end.map_or(0, str::len), false);
    }
    for (command, is_blank) in [(r"\label", true), (r"\href", false), (r"\url", false)] {
        if let Some(after) = after_command(tex, command) {
            let end = end_of_braces(after).unwrap_or(after.len());
            return (command.len() + end, is_blank);
        }
    }
    if after_command(tex, r"\relax").is_some() {
        return (r"\relax".len(), true);
    }
    // Chemistry of nothing makes nothing. No more than that is looked at, as a formula can have thousands of these.
    if let Some(after) = after_command(tex, r"\ce").or_else(|| after_command(tex, r"\pu")) {
        let is_something = |sign: char| !sign.is_ascii_whitespace() && !"{}".contains(sign);
        let nothing = &after[..after.find(is_something).unwrap_or(after.len())];
        if let Some(end) = end_of_braces(nothing) {
            return (r"\ce".len() + end, true);
        }
    }
    let sign = tex[1..].chars().next();
    (1 + sign.map_or(0, char::len_utf8), false)
}

/// Where the braces end that are next in `tex`, with those in them. `None` if they have no end.
fn end_of_braces(tex: &str) -> Option<usize> {
    let mut depth = 0;
    let mut is_escaped = false;
    for (at, sign) in tex.char_indices() {
        match sign {
            _ if is_escaped => {}
            '{' => depth += 1,
            '}' if depth <= 1 => return Some(at + 1),
            '}' => depth -= 1,
            _ => {}
        }
        is_escaped = sign == '\\' && !is_escaped;
    }
    None
}

/// What is after `command`, if `tex` starts with it.
fn after_command<'a>(tex: &'a str, command: &str) -> Option<&'a str> {
    let is_letter = |sign: char| sign.is_ascii_alphabetic() || sign == '@';
    let after = tex.strip_prefix(command)?;
    (!after.starts_with(is_letter)).then_some(after)
}

/// Reads what is after a `\begin` or `\end` and puts it back with the command. The environments that `RaTeX` would
/// number, each from (1) on, become those without numbers. `multline`, which it lacks, becomes `gather*`.
///
/// `RaTeX` holds the `\begin` while it reads the signs of a `²` before it. As a macro, one of these could take what is put
/// back here, and the `\begin` would get what comes after that, which nothing has counted.
fn environment(gullet: &mut MacroExpander, command: &str) -> ParseResult<()> {
    let (name, read) = argument(gullet)?;
    // A brace in it would end the argument somewhere else.
    if !name
        .chars()
        .all(|sign| sign.is_ascii_alphabetic() || sign == '*')
    {
        return Err(ParseError::msg(format!("no such environment: {name}")));
    }
    if command == r"\begin" && matches!(&*name, "alignat" | "alignat*" | "alignedat") {
        let (mut columns, read) = argument(gullet)?;
        columns.retain(|digit| digit.is_ascii_digit());
        if columns.len() > MAX_COLUMN_DIGITS {
            return Err(ParseError::msg("the formula has too many columns"));
        }
        put_back(gullet, &read, &columns);
    }
    let name = match &*name {
        "equation" => "equation*",
        "align" => "align*",
        "alignat" => "alignat*",
        "gather" | "multline" | "multline*" => "gather*",
        other => other,
    };
    // Only now, as the arguments can define macros too.
    let is_macro = |sign: &&str| gullet.get_macro(sign).is_some();
    if command == r"\begin" && SIGNS_OF_SMALL_ONES.iter().any(is_macro) {
        return Err(ParseError::msg("a letter or digit is a macro"));
    }
    put_back(gullet, &read, name);
    let mut token = read.end;
    command.clone_into(&mut token.text);
    token.noexpand = true;
    gullet.push_token(token);
    Ok(())
}

/// Runs the `command` of `RaTeX`, which expands what is after it or in it. A `\begin` or `\end` there gets expanded once
/// more when the parser comes to it, since a macro could give it other arguments until then.
fn expand_ahead(gullet: &mut MacroExpander, command: &str) -> ParseResult<()> {
    let engine = MacroExpander::new("", Mode::Math);
    let Some(MacroDefinition::Function(run)) = engine.get_macro(command) else {
        return Err(ParseError::msg(format!("the engine has no {command}")));
    };
    let mut tokens = run(gullet)?;
    let mut next = gullet.pop_token();
    for token in tokens.iter_mut().chain([&mut next]) {
        if matches!(&*token.text, r"\begin" | r"\end") {
            token.noexpand = false;
        }
    }
    gullet.push_token(next);
    gullet.push_tokens(tokens);
    Ok(())
}

/// Takes the next argument. The text is what its macros make of it.
fn argument(gullet: &mut MacroExpander) -> ParseResult<(String, ConsumedArg)> {
    let read = gullet.consume_arg(None)?;
    let tokens = gullet.expand_tokens(read.tokens.clone())?;
    // The first one is at the end.
    let text = tokens.iter().rev().map(|token| &*token.text).collect();
    Ok((text, read))
}

/// Puts `text` in braces before all that is still to read, in place of what was `read`. No sign of it is expanded again,
/// as one after a `\noexpand` can be a macro too.
fn put_back(gullet: &mut MacroExpander, read: &ConsumedArg, text: &str) {
    for sign in format!("{{{text}}}").chars().rev() {
        let mut token = read.end.clone();
        token.text = sign.to_string();
        token.noexpand = true;
        token.treat_as_relax = false;
        gullet.push_token(token);
    }
}

fn read(tex: &str, is_display: bool) -> Result<Vec<ParseNode>, String> {
    // The comment keeps a `\ ` at the end whole. `RaTeX` takes off the spaces there.
    let mut nodes = parse(&format!("{tex}\n%"))?;
    let is_tag = |node: &ParseNode| matches!(node, ParseNode::Tag { .. });
    let tags = nodes.iter().filter(|node| is_tag(node)).count();
    if tags > 1 {
        return Err("the formula has more than one tag".to_owned());
    }
    if take_tag(&mut nodes).is_some() {
        if !is_display {
            return Err("a formula in a line of text has a tag".to_owned());
        }
        // Only an environment puts a tag beside the formula. Within the braces the tag can stand anywhere, as `RaTeX`
        // leaves it to `raise_tags`, and an `\over` stays whole. The line break ends a comment.
        nodes = parse(&format!(
            "\\begin{{equation*}}{{{tex}\n}}\\end{{equation*}}"
        ))?;
    }
    raise_tags(&mut nodes);
    Ok(nodes)
}

/// Gives each row of the environments in `nodes`, also of those in a group or in each other, the tag in it. `RaTeX`
/// does not find one after a `\displaystyle`, a `\color` or the like, which hold all that follows them, and would draw
/// it as a part of the formula.
fn raise_tags(nodes: &mut [ParseNode]) {
    for node in nodes {
        let ParseNode::Array { body, tags, .. } = node else {
            for held in held(node) {
                raise_tags(held);
            }
            continue;
        };
        let mut raised = tags
            .take()
            .unwrap_or_else(|| vec![ArrayTag::Auto(false); body.len()]);
        for (row, place) in body.iter_mut().zip(&mut raised) {
            if matches!(place, ArrayTag::Auto(_))
                && let Some(tag) = take_tag(row)
            {
                *place = ArrayTag::Explicit(tag);
            }
            raise_tags(row);
        }
        *tags = Some(raised);
    }
}

/// Takes the last tag of `nodes`, also out of a group. It can stand before a full stop.
fn take_tag(nodes: &mut Vec<ParseNode>) -> Option<Vec<ParseNode>> {
    for at in (0..nodes.len()).rev() {
        if let ParseNode::Tag { tag, .. } = &mut nodes[at] {
            let tag = mem::take(tag);
            nodes.remove(at);
            return Some(tag);
        }
        if let Some(tag) = held(&mut nodes[at]).into_iter().rev().find_map(take_tag) {
            return Some(tag);
        }
    }
    None
}

/// What a group, a command for all that follows it, a `\left…\right` or an `\over` has in it, from left to right.
fn held(node: &mut ParseNode) -> Vec<&mut Vec<ParseNode>> {
    match node {
        ParseNode::OrdGroup { body, .. }
        | ParseNode::Color { body, .. }
        | ParseNode::Styling { body, .. }
        | ParseNode::Sizing { body, .. }
        | ParseNode::LeftRight { body, .. } => vec![body],
        ParseNode::Font { body, .. } => held(body),
        ParseNode::GenFrac { numer, denom, .. } => {
            let mut both = held(numer);
            both.extend(held(denom));
            both
        }
        _ => Vec::new(),
    }
}

fn lay_out(
    nodes: &[ParseNode],
    is_display: bool,
    borrowed: &Borrowed,
) -> Result<DisplayList, String> {
    let style = if is_display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let root = layout_with_fallback_metrics(
        nodes,
        &LayoutOptions {
            style,
            ..LayoutOptions::default()
        },
        borrowed.sizes(),
    );
    validate_layout(&root)?;
    let list = to_display_list(&root);
    // A formula can be only space, such as a `\quad`.
    if list.items.is_empty() && list.width == 0.0 {
        return Err("the formula is empty".to_owned());
    }
    // This does not hold for what is not a number either.
    let fits = |length: f64| (0.0..=MAX_EM).contains(&length);
    if !fits(list.width) || !fits(list.total_height()) {
        return Err(TOO_LARGE.to_owned());
    }
    if list.items.len() > MAX_ITEMS {
        return Err("the formula has too many letters and lines".to_owned());
    }
    Ok(list)
}

/// Turns the SVG of a formula of this size into pixels, `em` of them for one em, or fewer if there would be too many.
fn rasterise(svg: &str, size: Size, em: f32) -> Result<Bitmap, String> {
    let width = size.width + 2.0 * MARGIN;
    let height = size.ascent + size.descent + 2.0 * MARGIN;
    let (longer, shorter) = (width.max(height), width.min(height));
    let pixels = (longer * em)
        .ceil()
        .min(MAX_SIDE)
        .min((MAX_PIXELS * longer / shorter).sqrt().floor());
    let options = SvgRasterOptions::new(pixels as u32);
    let (width, height, rgba) =
        svg_rgba_with_options(svg.as_bytes(), &options).map_err(|err| err.to_string())?;
    Ok(Bitmap {
        width,
        height,
        rgba,
        size,
    })
}
