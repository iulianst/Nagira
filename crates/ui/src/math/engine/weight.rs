//! Counts what a parsed formula has. What the engine makes of it is known only when it is laid out, and a short formula
//! can take hundreds of megabytes there.

use std::mem;

use ratex_parser::ParseNode;
use ratex_parser::parse_node::{ArrayTag, ProofBranch};
use ratex_types::Color;

/// How many pieces of any kind a formula can have.
pub(super) const MAX_PIECES: usize = 20_000;

/// How many of them can stretch. Each of these gets about 400 points when it is laid out.
pub(super) const MAX_STRETCHED: usize = 500;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Count {
    pub(super) pieces: usize,
    /// Braces, long arrows and wide accents.
    pub(super) stretched: usize,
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
/// underlined. In the TeX not every link can be found, as a macro can make one. And black behind letters becomes
/// `almost_black`.
pub(super) fn count_and_adapt(nodes: &mut [ParseNode]) -> Count {
    let mut total = Count::default();
    // A list of its own, since a call for each level could overflow the stack.
    let mut waiting = Waiting {
        nodes: Vec::new(),
        copies: 1,
    };
    waiting.all(nodes);
    while let Some((node, copies)) = waiting.nodes.pop() {
        total.pieces = total.pieces.saturating_add(copies);
        if stretches(node) {
            total.stretched = total.stretched.saturating_add(copies);
        }
        if total.is_too_much() {
            break;
        }
        adapt(node);
        waiting.copies = copies;
        waiting.within(node);
    }
    total
}

fn adapt(node: &mut ParseNode) {
    match node {
        ParseNode::Href { mode, body, .. } => {
            *node = ParseNode::OrdGroup {
                mode: *mode,
                body: mem::take(body),
                semisimple: None,
                loc: None,
            };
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
    /// Each with how often it is laid out.
    nodes: Vec<(&'a mut ParseNode, usize)>,
    /// How often the next ones are laid out.
    copies: usize,
}

impl<'a> Waiting<'a> {
    fn all(&mut self, nodes: impl IntoIterator<Item = &'a mut ParseNode>) {
        let copies = self.copies;
        self.nodes
            .extend(nodes.into_iter().map(|node| (node, copies)));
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
