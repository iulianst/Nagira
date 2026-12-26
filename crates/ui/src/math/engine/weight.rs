//! Counts what a parsed formula has. What the engine makes of it is known only when it is laid out, and a short formula
//! can take hundreds of megabytes there.

use std::mem;
use std::rc::Rc;

use ratex_font::{FontId, get_char_metrics};
use ratex_parser::ParseNode;
use ratex_parser::parse_node::{ArrayTag, Mode, ProofBranch};
use ratex_types::Color;

use super::borrowed::WIDE_SPACE;

/// How many pieces of any kind a formula can have.
pub(super) const MAX_PIECES: usize = 20_000;

/// How many of them can stretch. Each of these gets about 400 points when it is laid out.
pub(super) const MAX_STRETCHED: usize = 500;

/// The color of what is in no mark: that of the ink.
const NO_MARK: &str = "#000000";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Count {
    pub(super) pieces: usize,
    /// Braces, long arrows and wide accents.
    pub(super) stretched: usize,
    /// Whether a letter has a mark, such as an accent, that the engine would leave out.
    pub(super) loses_mark: bool,
}

impl Count {
    pub(super) fn is_too_much(self) -> bool {
        self.pieces > MAX_PIECES || self.stretched > MAX_STRETCHED
    }
}

/// Counts what is in `nodes`, up to where it is too much. What the engine lays out twice counts twice: what is in a
/// `\pmb` or beside the arrow of a diagram.
///
/// On the way, a link becomes a group with its text, since a click on it does nothing. The engine would draw it blue and
/// underlined. In the TeX not every link can be found, as a macro can make one. Black behind letters becomes
/// `almost_black`. Letters that the `KaTeX` fonts lack go where the engine asks how wide they are. And signs that it would
/// leave out or take for another one become what it draws.
pub(super) fn count_and_adapt(nodes: &mut [ParseNode]) -> Count {
    count(nodes, None)
}

/// The same for a formula with marks. All that has a color of its own gets the one of the mark around it.
pub(super) fn count_and_recolor(nodes: &mut [ParseNode]) -> Count {
    count(nodes, Some(NO_MARK.into()))
}

/// `mark` is the color of the mark around `nodes`, if there are marks.
fn count(nodes: &mut [ParseNode], mark: Option<Rc<str>>) -> Count {
    let mut total = Count::default();
    // A list of its own, since a call for each level could overflow the stack.
    let mut waiting = Waiting {
        nodes: Vec::new(),
        copies: 1,
        mark,
    };
    waiting.all(nodes);
    while let Some((node, copies, mark)) = waiting.nodes.pop() {
        total.pieces = total.pieces.saturating_add(copies);
        if stretches(node) {
            total.stretched = total.stretched.saturating_add(copies);
        }
        if total.is_too_much() {
            break;
        }
        total.loses_mark |= loses_mark(node);
        adapt(node);
        waiting.copies = copies;
        waiting.mark = mark.map(|mark| recolor(node, mark));
        waiting.within(node);
    }
    total
}

/// The parser makes accents of the marks of Latin letters only. With others they stay in the text of the letter, of which
/// the engine draws the first sign alone.
fn loses_mark(node: &ParseNode) -> bool {
    let is_mark = |sign| matches!(sign, '\u{300}'..='\u{36F}');
    matches!(node, ParseNode::MathOrd { text, .. } | ParseNode::TextOrd { text, .. }
        if text.chars().skip(1).any(is_mark))
}

fn adapt(node: &mut ParseNode) {
    match node {
        ParseNode::Href { mode, body, .. } => {
            *node = group(*mode, mem::take(body));
        }
        // The engine leaves out an accent that stands alone, such as a `˚`.
        ParseNode::AccentToken { mode, text, .. } => {
            *node = ParseNode::TextOrd {
                mode: *mode,
                text: mem::take(text),
                loc: None,
            };
        }
        ParseNode::OperatorName { body, .. } => {
            for node in body {
                let (ParseNode::MathOrd { mode, text, .. } | ParseNode::TextOrd { mode, text, .. }) =
                    &*node
                else {
                    continue;
                };
                // Of a command, such as `\_`, the engine would draw the backslash.
                let is_own =
                    |sign: &char| *sign == '\\' || is_lacked(*sign, &[FontId::MainRegular]);
                let Some(sign) = text.chars().next().filter(is_own) else {
                    continue;
                };
                // As a sign of a formula it would be italic, and the name of an operator is upright.
                let own = if matches!(sign, '\u{391}'..='\u{3C9}') {
                    text_letter(text.clone())
                } else {
                    node.clone()
                };
                *node = group(*mode, vec![own]);
            }
        }
        ParseNode::Verb {
            mode, body, star, ..
        } => {
            let is_lacked =
                |letter| is_lacked(letter, &[FontId::TypewriterRegular, FontId::MainRegular]);
            if body.chars().any(is_lacked) {
                let letters = body.chars().map(|letter| {
                    if is_lacked(letter) {
                        text_letter(letter.to_string())
                    } else {
                        ParseNode::Verb {
                            mode: *mode,
                            body: letter.to_string(),
                            star: *star,
                            loc: None,
                        }
                    }
                });
                *node = group(*mode, letters.collect());
            }
        }
        ParseNode::Enclose {
            background_color: Some(color),
            ..
        } => *color = almost_black(color),
        ParseNode::Html { attributes, .. } => {
            if let Some(style) = attributes.get_mut("style") {
                let parts: Vec<_> = style.split(';').map(style_part).collect();
                *style = parts.join(";");
            }
        }
        _ => {}
    }
}

/// Gives `node` the color of the `mark` around it, instead of its own. The result is the mark for what is in it.
fn recolor(node: &mut ParseNode, mark: Rc<str>) -> Rc<str> {
    match node {
        ParseNode::Html { attributes, .. } => {
            let style = attributes.get("style");
            let own = style.and_then(|style| style.strip_prefix("color:"));
            return own.map_or(mark, Rc::from);
        }
        ParseNode::Color { color, .. } => mark.as_ref().clone_into(color),
        ParseNode::Enclose {
            background_color,
            border_color,
            ..
        } => {
            let colors = [background_color, border_color].into_iter().flatten();
            // With a color that it does not know, the engine draws no background.
            for color in colors.filter(|color| Color::parse(color).is_some()) {
                mark.as_ref().clone_into(color);
            }
        }
        _ => {}
    }
    mark
}

fn group(mode: Mode, body: Vec<ParseNode>) -> ParseNode {
    ParseNode::OrdGroup {
        mode,
        body,
        semisimple: None,
        loc: None,
    }
}

/// A letter as in a `\text`.
fn text_letter(text: String) -> ParseNode {
    ParseNode::TextOrd {
        mode: Mode::Text,
        text,
        loc: None,
    }
}

/// Whether none of these fonts has `letter`. In an `\operatorname` and a `\verb` the engine takes it for half an em wide
/// then, and letters would be drawn over each other.
fn is_lacked(letter: char, fonts: &[FontId]) -> bool {
    let is_there = |font: &FontId| get_char_metrics(*font, letter.into()).is_some();
    (!letter.is_whitespace() || letter == WIDE_SPACE) && !fonts.iter().any(is_there)
}

/// A part of the style of a `\htmlStyle`, such as `color:red`, with `almost_black` for a black background.
fn style_part(part: &str) -> String {
    match part.split_once(':') {
        Some((name, color))
            if matches!(
                &*name.trim().to_ascii_lowercase(),
                "background" | "background-color"
            ) =>
        {
            format!("{name}:{}", almost_black(color.trim()))
        }
        _ => part.to_owned(),
    }
}

/// `color`, but black with a trace of blue, which nobody sees. Exact black gets the color of the ink when it is drawn, and
/// letters of that color could not be seen on it.
fn almost_black(color: &str) -> String {
    match Color::parse(color) {
        Some(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a,
        }) => format!("#000001{:02x}", (a * 255.0).round() as u8),
        _ => color.to_owned(),
    }
}

fn stretches(node: &ParseNode) -> bool {
    match node {
        ParseNode::Accent { is_stretchy, .. } => *is_stretchy == Some(true),
        ParseNode::HorizBrace { .. }
        | ParseNode::XArrow { .. }
        | ParseNode::CdArrow { .. }
        | ParseNode::AccentUnder { .. } => true,
        _ => false,
    }
}

/// The nodes still to count.
struct Waiting<'a> {
    /// Each with how often it is laid out, and the color of the mark around it.
    nodes: Vec<(&'a mut ParseNode, usize, Option<Rc<str>>)>,
    /// How often the next ones are laid out.
    copies: usize,
    /// The mark around the next ones, if there are marks.
    mark: Option<Rc<str>>,
}

impl<'a> Waiting<'a> {
    fn all(&mut self, nodes: impl IntoIterator<Item = &'a mut ParseNode>) {
        let copies = self.copies;
        let mark = &self.mark;
        let nodes = nodes.into_iter();
        self.nodes
            .extend(nodes.map(|node| (node, copies, mark.clone())));
    }

    /// Adds what `node` holds. Without a `_`, so that a kind that a later version adds has to be thought of.
    fn within(&mut self, node: &'a mut ParseNode) {
        match node {
            ParseNode::Atom { .. }
            | ParseNode::MathOrd { .. }
            | ParseNode::TextOrd { .. }
            | ParseNode::OpToken { .. }
            | ParseNode::AccentToken { .. }
            | ParseNode::SpacingNode { .. }
            | ParseNode::ColorToken { .. }
            | ParseNode::Size { .. }
            | ParseNode::DelimSizing { .. }
            | ParseNode::LeftRightRight { .. }
            | ParseNode::Middle { .. }
            | ParseNode::Rule { .. }
            | ParseNode::Kern { .. }
            | ParseNode::Environment { .. }
            | ParseNode::Cr { .. }
            | ParseNode::Infix { .. }
            | ParseNode::Internal { .. }
            | ParseNode::Verb { .. }
            | ParseNode::Url { .. }
            | ParseNode::Raw { .. }
            | ParseNode::NoNumber { .. }
            | ParseNode::IncludeGraphics { .. } => {}

            ParseNode::Pmb { body, .. } => {
                self.copies = self.copies.saturating_mul(2);
                self.all(body);
            }
            ParseNode::OrdGroup { body, .. }
            | ParseNode::OperatorName { body, .. }
            | ParseNode::Text { body, .. }
            | ParseNode::Color { body, .. }
            | ParseNode::Styling { body, .. }
            | ParseNode::Sizing { body, .. }
            | ParseNode::LeftRight { body, .. }
            | ParseNode::Phantom { body, .. }
            | ParseNode::MClass { body, .. }
            | ParseNode::Href { body, .. }
            | ParseNode::HBox { body, .. }
            | ParseNode::Html { body, .. } => self.all(body),
            ParseNode::Op { body, .. } => self.all(body.iter_mut().flatten()),

            ParseNode::Accent { base: body, .. }
            | ParseNode::AccentUnder { base: body, .. }
            | ParseNode::HorizBrace { base: body, .. }
            | ParseNode::Font { body, .. }
            | ParseNode::Overline { body, .. }
            | ParseNode::Underline { body, .. }
            | ParseNode::VPhantom { body, .. }
            | ParseNode::Smash { body, .. }
            | ParseNode::Enclose { body, .. }
            | ParseNode::Lap { body, .. }
            | ParseNode::RaiseBox { body, .. }
            | ParseNode::VCenter { body, .. }
            | ParseNode::CdLabel { label: body, .. }
            | ParseNode::CdLabelParent { fragment: body, .. } => self.all([&mut **body]),

            ParseNode::SupSub { base, sup, sub, .. } => {
                self.all(
                    [base, sup, sub]
                        .into_iter()
                        .flatten()
                        .map(|node| &mut **node),
                );
            }
            ParseNode::GenFrac { numer, denom, .. } => self.all([&mut **numer, &mut **denom]),
            ParseNode::Sqrt { body, index, .. } => {
                self.all([&mut **body]);
                self.all(index.as_deref_mut());
            }
            ParseNode::XArrow { body, below, .. } => {
                self.all([&mut **body]);
                self.all(below.as_deref_mut());
            }
            ParseNode::CdArrow {
                label_above,
                label_below,
                ..
            } => {
                // The engine lays these out twice, so diagrams within each other would take twice as long at each level.
                self.copies = self.copies.saturating_mul(2);
                let labels = [label_above, label_below];
                self.all(labels.into_iter().flatten().map(|node| &mut **node));
            }
            ParseNode::Array { body, tags, .. } => {
                self.all(body.iter_mut().flatten());
                for tag in tags.iter_mut().flatten() {
                    if let ArrayTag::Explicit(tag) = tag {
                        self.all(tag);
                    }
                }
            }
            ParseNode::MathChoice {
                display,
                text,
                script,
                scriptscript,
                ..
            } => self.all([display, text, script, scriptscript].into_iter().flatten()),
            ParseNode::Tag { body, tag, .. } => self.all(body.iter_mut().chain(tag)),
            ParseNode::HtmlMathMl { html, mathml, .. } => self.all(html.iter_mut().chain(mathml)),
            ParseNode::ProofTree { tree, .. } => self.proof(tree),
        }
    }

    fn proof(&mut self, tree: &'a mut ProofBranch) {
        let mut branches = vec![tree];
        while let Some(branch) = branches.pop() {
            self.all(&mut branch.conclusion);
            self.all(branch.left_label.iter_mut().flatten());
            self.all(branch.right_label.iter_mut().flatten());
            branches.extend(&mut branch.premises);
        }
    }
}
