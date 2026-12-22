//! M1 spike 2: can `rune-edit` show a Markdown document live, over its raw source? The field holds
//! the source text unchanged. Syntax markers are hidden with concealed ranges, content is styled
//! with marks, block styles and spans, and tables and images sit in the text flow as line widgets.
//! The derivation is in [`overlay`]; this module is the editor around it.

#![forbid(unsafe_code)]

mod overlay;

use std::ops::Range;

use rune::tok::{self, type_};
use rune::{
    Cx, El, SelectionChange, TextEdit, TextStyle, Tx, auto_grow, col, el, row, text, text_input,
};

pub use overlay::{Overlay, Widget, decorate};

/// The height reserved under an image line.
const IMAGE_HEIGHT: f32 = 180.0;
/// The height reserved under a rule line: the divider and the space around it.
const RULE_HEIGHT: f32 = 24.0;

/// The editor's state: the text model, and the overlay derived from its text and caret.
#[derive(Clone)]
pub struct State {
    pub edit: TextEdit,
    pub overlay: Overlay,
    reveal: Range<usize>,
}

impl State {
    #[must_use]
    pub fn new(source: &str) -> Self {
        let mut state = Self {
            edit: TextEdit::new(source).rich(),
            overlay: Overlay::default(),
            reveal: 0..0,
        };
        state.refresh();
        state
    }

    /// Derives the overlay from the current text and caret, and applies it to the model. The
    /// text itself is never changed here.
    pub fn refresh(&mut self) {
        let (start, end) = self.edit.range();
        self.reveal = start..end;
        self.overlay = decorate(&self.edit.text, self.reveal.clone());
        self.edit
            .set_concealed(self.overlay.concealed.iter().cloned());
        self.edit.set_marks(self.overlay.marks.clone());
        self.edit.set_blocks(self.overlay.blocks.clone());
    }
}

fn edited(s: &mut State) -> &mut TextEdit {
    s.refresh();
    &mut s.edit
}

fn caret_moved(s: &mut State, _: &SelectionChange, _: &mut Tx) {
    s.refresh();
}

/// The whole document, one editable field: what the spike shows.
pub fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(false);
    let field = text_input(&s.edit, TextStyle::new(16.0, 400.0))
        .key("document")
        .label("Markdown document")
        .w_full()
        .color(t.text)
        .decorations(s.overlay.spans.clone())
        .on_edit(edited)
        .on_selection_change(caret_moved);
    col()
        .w_full()
        .h_full()
        .padding(24.0)
        .fill(t.bg)
        .child(auto_grow(add_widgets(field, &s.overlay, &t), 1, usize::MAX))
}

/// Adds the overlay's widgets to a field as line widgets: tables, images and rules sit in the text flow.
#[must_use]
pub fn add_widgets(mut field: El, overlay: &Overlay, t: &tok::Theme) -> El {
    for widget in &overlay.widgets {
        field = match widget {
            Widget::Table { at, rows } => field.line_widget_auto(*at, table(rows, t)),
            Widget::Image { at, alt } => field.line_widget(*at, IMAGE_HEIGHT, image(alt, t)),
            Widget::Rule { at } => field.line_widget(*at, RULE_HEIGHT, rule(t)),
        };
    }
    field
}

fn table(rows: &[Vec<String>], t: &tok::Theme) -> El {
    let mut grid = col()
        .w_full()
        .fill(t.card)
        .radius(6.0)
        .padding(8.0)
        .gap(6.0);
    for cells in rows {
        let mut line = row().w_full().gap(16.0);
        for cell in cells {
            line = line.child(text(cell.clone()).font(type_::BODY).color(t.text));
        }
        grid = grid.child(line);
    }
    grid
}

fn rule(t: &tok::Theme) -> El {
    el().w_full().h(1.0).fill(t.text_secondary)
}

fn image(alt: &str, t: &tok::Theme) -> El {
    el().w_full()
        .h(IMAGE_HEIGHT - 12.0)
        .radius(6.0)
        .fill(t.card)
        .center()
        .child(text(alt.to_owned()).color(t.text_secondary))
}

/// The text the field draws: the source with its hidden ranges removed.
pub fn shown(state: &State) -> String {
    state.edit.display().0
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mark;

    #[test]
    fn inline_syntax_is_hidden_and_the_text_is_unchanged() {
        let source = "A **bold** and *em* and `code` and [link](https://example.com).\n";
        let state = State::new(source);
        assert_eq!(state.edit.text, source);
        assert_eq!(shown(&state), "A bold and em and code and link.\n");
    }

    #[test]
    fn single_tildes_and_unclosed_fences_keep_their_content() {
        for source in ["~ab~\n", "~é~\n"] {
            let overlay = State::new(source).overlay;
            let end = source.len() - 2;
            assert!(
                overlay.marks.iter().any(|m| m.start == 1 && m.end == end),
                "{source:?}: {:?}",
                overlay.marks
            );
        }
        let open = State::new("```\nlet x = 1;");
        assert!(
            open.overlay.concealed.iter().all(|h| h.end <= 4),
            "{:?}",
            open.overlay.concealed
        );
    }

    #[test]
    fn content_gets_its_marks() {
        let state = State::new("A **bold** *em* `code` [link](https://example.com)\n");
        let marks: Vec<(String, Mark)> = state
            .overlay
            .marks
            .iter()
            .map(|m| (state.edit.text[m.range()].to_owned(), m.mark.clone()))
            .collect();
        assert!(marks.contains(&("bold".into(), Mark::Bold)), "{marks:?}");
        assert!(marks.contains(&("em".into(), Mark::Italic)), "{marks:?}");
        assert!(marks.contains(&("code".into(), Mark::Code)), "{marks:?}");
        assert!(
            marks.contains(&("link".into(), Mark::Link("https://example.com".into()))),
            "{marks:?}"
        );
    }

    #[test]
    fn block_syntax_gets_block_styles_and_hidden_markers() {
        let source = "# Title\n\n> quote\n\n- item\n1. two\n\n```rust\nfn x() {}\n```\nafter\n";
        let state = State::new(source);
        assert_eq!(state.edit.text, source);
        let blocks = &state.overlay.blocks;
        assert_eq!(blocks[0], rune::Block::Heading(1));
        assert_eq!(blocks[2], rune::Block::Quote);
        assert_eq!(blocks[4], rune::Block::Bullet(0));
        assert_eq!(blocks[5], rune::Block::Numbered(0));
        assert_eq!(blocks[9], rune::Block::Code);
        assert_eq!(
            shown(&state),
            "Title\n\nquote\n\nitem\ntwo\n\nfn x() {}\nafter\n"
        );
    }

    #[test]
    fn a_table_is_one_widget_and_its_source_is_hidden() {
        let source = "Intro\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\nAfter\n";
        let state = State::new(source);
        assert_eq!(state.edit.text, source);
        assert_eq!(
            state.overlay.widgets,
            vec![Widget::Table {
                at: 7,
                rows: vec![vec!["A".into(), "B".into()], vec!["1".into(), "2".into()],],
            }]
        );
        assert_eq!(shown(&state), "Intro\n\n\nAfter\n");
    }

    #[test]
    fn a_rule_is_a_widget_and_its_source_is_hidden() {
        let state = State::new("A\n\n---\n\nB\n");
        assert_eq!(state.overlay.widgets, vec![Widget::Rule { at: 3 }]);
        assert_eq!(shown(&state), "A\n\n\nB\n");
    }

    #[test]
    fn an_image_is_a_widget_and_its_source_is_hidden() {
        let state = State::new("![logo](logo.png)\n");
        assert_eq!(
            state.overlay.widgets,
            vec![Widget::Image {
                at: 0,
                alt: "logo".into()
            }]
        );
        assert_eq!(shown(&state), "\n");
    }

    #[test]
    fn the_caret_reveals_the_markers_of_its_construct() {
        let source = "A **bold** end\n";
        let mut state = State::new(source);
        assert_eq!(shown(&state), "A bold end\n");
        state.reveal = 4..4;
        let overlay = decorate(source, state.reveal.clone());
        state.overlay = overlay;
        state
            .edit
            .set_concealed(state.overlay.concealed.iter().cloned());
        assert_eq!(shown(&state), "A **bold** end\n");
    }

    #[test]
    fn refreshing_never_changes_the_text() {
        let source = "# H\n\n| a |\n|---|\n| b |\n\n**x** ![i](i.png)\n";
        let mut state = State::new(source);
        for _ in 0..3 {
            state.refresh();
            assert_eq!(state.edit.text, source);
        }
    }
}
