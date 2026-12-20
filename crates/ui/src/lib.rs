//! Nagira UI: the thin view layer over Rune, and the only crate that touches Rune.
//!
//! Paints the framework-free display rows ([`nagira_render::Row`]) with the light theme
//! (following the system setting is the next step of M2). One row is one element; the
//! scrolling viewport lays them out.

#![forbid(unsafe_code)]

use nagira_render::{Role, Row, Style};
use rune::tok::{self, type_};
use rune::{Cx, El, ScrollSpec, col, el, text};

/// The view state: the display rows of the open document.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The display rows, in document order.
    pub rows: Vec<Row>,
}

/// The app view: a scrolling column of display rows.
pub fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(false);
    col().w_full().h_full().fill(t.bg).child(
        col()
            .key("doc")
            .w_full()
            .grow(1.0)
            .shrink()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .px(24.0)
            .py(16.0)
            .gap(6.0)
            .children(s.rows.iter().map(|row| row_el(row, &t))),
    )
}

/// Paints one display row.
fn row_el(row: &Row, t: &tok::Theme) -> El {
    match row.role {
        Role::ThematicBreak => el()
            .w_full()
            .h(1.0)
            .fill(t.separator)
            .pl(row.depth as f32 * INDENT),
        _ => text(row.text.as_str())
            .font(font(row.role))
            .color(t.text)
            .wrap()
            .spans(rune_spans(row))
            .text_decorations(
                row.spans
                    .iter()
                    .filter(|s| s.style == Style::Strikethrough)
                    .map(|s| {
                        rune::TextDecoration::new(
                            s.range.start as usize..s.range.end as usize,
                            rune::DecorationLine::Strikethrough,
                        )
                    }),
            )
            .pl(row.depth as f32 * INDENT),
    }
}

/// How much one nesting level indents, in points.
const INDENT: f32 = 20.0;

/// The font of a row's role: heading sizes per level, body, mono for code.
fn font(role: Role) -> tok::TextStyle {
    match role {
        Role::Heading(level) => {
            let size = match level {
                1 => 28.0,
                2 => 23.0,
                3 => 19.0,
                4 => 16.5,
                5 => 14.5,
                _ => 13.0,
            };
            tok::TextStyle::new(size, 600.0)
        }
        Role::TableHead => tok::TextStyle::new(13.0, 600.0),
        Role::CodeBlock => type_::BODY.mono(),
        _ => type_::BODY,
    }
}

/// Maps the display spans to Rune's decoration spans.
fn rune_spans(row: &Row) -> Vec<rune::Span> {
    let link = tok::accent(0, false);
    row.spans
        .iter()
        .map(|span| {
            let mut s = rune::Span::new(span.range.start as usize, span.range.end as usize);
            s = match span.style {
                Style::Strong => s.bold(),
                Style::Emphasis => s.italic(),
                Style::Code => s.mono(),
                Style::Link => s.color(link),
                Style::Strikethrough => s,
            };
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_markdown::parse;
    use rune::{Env, Runtime};

    fn state_of(markdown: &str) -> State {
        State {
            rows: nagira_render::rows(&parse(markdown)),
        }
    }

    #[test]
    fn the_view_builds_and_frames_a_document() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (480.0, 320.0), env);
        rt.frame(0.0);
        assert!(rt.find("doc").is_some());
    }

    #[test]
    fn an_empty_document_still_frames() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env);
        rt.frame(0.0);
    }
}
