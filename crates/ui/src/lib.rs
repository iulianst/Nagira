//! Nagira UI: the thin view layer over Rune, and the only crate that touches Rune.
//!
//! Paints the framework-free display items ([`nagira_render::Item`]) with Rune's light or dark
//! theme following the system setting. Most items are one text element or a rule; a code block is
//! a bordered card and a table is a grid of aligned cells. The scrolling viewport lays them out,
//! Ctrl + mouse wheel zooms the text in small steps, and dropping a file onto the window opens it,
//! replacing the current document.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use nagira_core::{CoreError, Source};
use nagira_markdown::parse;
use nagira_render::{Cell, ColumnAlign, Item, Role, Row, Span, Style, Table};
use rune::el::{Align, GridTrack};
use rune::tok::{self, type_};
use rune::{Cx, El, MagnifyEvent, ScrollPos, ScrollSpec, SpanBox, Tx, WheelEvent, col, el, text};

/// The view state: the display items of the open document and its text zoom.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The display items, in document order.
    pub items: Vec<Item>,
    /// Text zoom in whole steps of [`FONT_ZOOM_STEP`]; 0 is the default size.
    font_steps: i32,
    /// Wheel notches not yet enough for a whole font step.
    pending_notches: f32,
    /// Vertical scroll offset of the document viewport, in content points. Tracked so a zoom can
    /// keep the viewport center anchored.
    scroll_y: f32,
    /// Height of the document viewport, in points.
    viewport_h: f32,
}

impl State {
    /// Creates view state for `items` at the default text size.
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }

    /// Font scale for the text zoom: 1.0 at the default size.
    fn font_scale(&self) -> f32 {
        1.0 + self.font_steps as f32 * FONT_ZOOM_STEP
    }

    /// Applies wheel notches to the text zoom, one whole notch per font step.
    fn zoom_by_notches(&mut self, notches: f32) {
        if !notches.is_finite() {
            return;
        }
        self.pending_notches += notches;
        let steps = self.pending_notches.trunc();
        if steps == 0.0 {
            return;
        }
        self.pending_notches -= steps;
        self.font_steps = self
            .font_steps
            .saturating_add(steps as i32)
            .clamp(MIN_FONT_ZOOM_STEPS, MAX_FONT_ZOOM_STEPS);
    }
}

/// Loads `path` as a Markdown document into display items. Reading only: the file on disk is
/// never rewritten, so opening and closing without edits leaves the original bytes untouched.
pub fn load_items(path: &Path) -> Result<Vec<Item>, CoreError> {
    let source = Source::load(path)?;
    Ok(nagira_render::items(&parse(source.text())))
}

/// The window title: the app name, plus the open file's path when there is one.
pub fn window_title(path: Option<&Path>) -> String {
    match path {
        Some(path) => format!("Nagira — {}", path.display()),
        None => "Nagira".to_string(),
    }
}

/// Opens the first file dropped on the window, replacing the current document. A failed load
/// keeps the current document and title. The dropped file is only ever read.
fn drop_open(s: &mut State, files: &[PathBuf], tx: &mut rune::Tx) {
    let Some(path) = files.first() else {
        return;
    };
    match load_items(path) {
        Ok(items) => {
            s.items = items;
            // Rune keeps the scroll offset when the items change; a newly opened document
            // starts at its top, as one opened from the command line does.
            tx.scroll_to_y("doc", 0.0);
            tx.set_title(window_title(Some(path)));
        }
        Err(err) => eprintln!("nagira: {err}"),
    }
}

/// The app view: a centered page column of display items.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let t = theme(dark);
    let link = tok::accent(0, dark);
    let scale = s.font_scale();
    col()
        .key("app")
        .w_full()
        .h_full()
        .fill(t.bg)
        .items_center()
        .on_magnify(magnify_zoom)
        .on_wheel(wheel_zoom)
        .on_drop_files(drop_open)
        .child(
            col()
                .key("doc")
                .w_full()
                .max_w(PAGE_WIDTH)
                .grow(1.0)
                .shrink()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .on_scroll_offset_state(track_scroll)
                .px(PAGE_PAD_X)
                .py(PAGE_PAD_Y)
                .gap(ITEM_GAP)
                .children(s.items.iter().map(|item| item_el(item, &t, link, scale))),
        )
}

/// Handles Ctrl + wheel magnification (notched wheels and pixel-precise Ctrl + scroll).
fn magnify_zoom(s: &mut State, e: MagnifyEvent, tx: &mut Tx) -> bool {
    if !e.wheel || e.cancelled {
        return false;
    }
    let notches = match e.ticks {
        Some(ticks) if ticks != 0.0 => ticks,
        // Pixel-precise Ctrl + scroll reports `dy / 200`; one notch is delta 0.2.
        _ => e.delta / WHEEL_NOTCH_MAGNIFY_DELTA,
    };
    if !notches.is_finite() || notches == 0.0 {
        return false;
    }
    let old_scale = s.font_scale();
    s.zoom_by_notches(notches);
    anchor_zoom(s, old_scale, tx);
    true
}

/// Handles Ctrl + wheel on platforms where it arrives as a wheel event (macOS).
fn wheel_zoom(s: &mut State, e: WheelEvent, tx: &mut Tx) -> bool {
    if !e.mods.ctrl || e.mods.alt || e.touch || e.cancelled {
        return false;
    }
    let notches = match e.ticks {
        Some(ticks) if ticks != 0.0 => ticks,
        _ => e.dy / WHEEL_NOTCH_POINTS,
    };
    if !notches.is_finite() || notches == 0.0 {
        return false;
    }
    let old_scale = s.font_scale();
    s.zoom_by_notches(notches);
    anchor_zoom(s, old_scale, tx);
    true
}

/// Records where the document viewport is scrolled, so a zoom can keep its center anchored. The
/// view never reads these, so `live_only` keeps a scroll from rebuilding the whole document.
fn track_scroll(s: &mut State, pos: ScrollPos, tx: &mut Tx) {
    s.scroll_y = pos.offset[1];
    s.viewport_h = pos.viewport[1];
    tx.live_only();
}

/// Keeps the viewport center fixed when a zoom changed the font scale: the text the reader is
/// looking at stays under their eyes instead of drifting, as it does when the scroll offset is
/// simply kept while the content grows.
fn anchor_zoom(s: &State, old_scale: f32, tx: &mut Tx) {
    let new_scale = s.font_scale();
    if old_scale <= 0.0 || new_scale <= 0.0 || new_scale == old_scale {
        return;
    }
    let target = anchored_scroll(s.scroll_y, s.viewport_h, new_scale / old_scale);
    tx.scroll_to_y("doc", target);
}

/// The scroll offset that keeps the viewport center fixed when the font scale changes by `r`.
/// Text grows with the zoom, so a point at content offset `scroll + h / 2` moves to
/// `(scroll + h / 2) * r`; requiring it to stay at the center (`scroll' + h / 2`) gives
/// `r * scroll + (r - 1) * h / 2`.
fn anchored_scroll(scroll: f32, viewport_h: f32, r: f32) -> f32 {
    r * scroll + (r - 1.0) * viewport_h / 2.0
}

/// Paints one display item.
fn item_el(item: &Item, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    match item {
        Item::Row(row) => row_el(row, t, link, scale),
        Item::Table(table) => table_el(table, t, link, scale),
    }
}

/// Paints one display row.
fn row_el(row: &Row, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    match row.role {
        Role::ThematicBreak => el()
            .w_full()
            .h(1.0)
            .fill(t.separator)
            .pl(row.depth as f32 * INDENT),
        Role::CodeBlock => code_el(row, t, scale),
        _ => text(row.text.as_str())
            .font(font(row.role, scale))
            .color(t.text)
            .wrap()
            .spans(rune_spans(&row.spans, link))
            .span_boxes(rune_code_boxes(&row.spans, t))
            .text_decorations(rune_decorations(&row.spans))
            .pl(row.depth as f32 * INDENT),
    }
}

/// Paints a code block in a bordered card whose text wraps inside it.
fn code_el(row: &Row, t: &tok::Theme, scale: f32) -> El {
    let card = el()
        .role("code")
        .w_full()
        .fill(t.card)
        .border(BORDER_WIDTH, t.card_border)
        .radius(CARD_RADIUS)
        .clip_rounded(CARD_RADIUS)
        .px(CODE_PAD_X)
        .py(CODE_PAD_Y)
        .child(
            text(row.text.as_str())
                .w_full()
                .font(code_font(scale))
                .color(t.text)
                .wrap(),
        );
    let indent = row.depth as f32 * INDENT;
    if indent > 0.0 {
        el().w_full().pl(indent).child(card)
    } else {
        card
    }
}

/// Paints a table as a grid with shared columns, grid lines and per-column alignment.
fn table_el(table: &Table, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    let columns = table
        .alignments
        .len()
        .max(table.head.len())
        .max(table.rows.iter().map(|row| row.len()).max().unwrap_or(0));
    let wrapper = el().w_full().pl(table.depth as f32 * INDENT);
    if columns == 0 {
        return wrapper;
    }
    let rows = table.rows.len() + 1;
    let tracks = vec![GridTrack::auto(); columns];
    let mut grid = el()
        .role("table")
        .w_full()
        .grid_columns(&tracks)
        .row_count(rows)
        .column_count(columns)
        .fill(t.card)
        .radius(CARD_RADIUS)
        .border(BORDER_WIDTH, t.card_border)
        .clip_rounded(CARD_RADIUS);
    for row in 0..rows {
        let header = row == 0;
        let cells = if header {
            table.head.as_slice()
        } else {
            table.rows.get(row - 1).map_or(&[][..], Vec::as_slice)
        };
        for (column, cell) in cells.iter().enumerate() {
            let slot = CellSlot {
                column,
                columns,
                row,
                rows,
                header,
            };
            let alignment = table.alignments.get(column).copied().unwrap_or_default();
            grid = grid.child(cell_el(cell, slot, alignment, t, link, scale));
        }
    }
    wrapper.child(grid)
}

/// Where one cell sits in the table grid, for accessible indices and grid lines.
#[derive(Clone, Copy)]
struct CellSlot {
    column: usize,
    columns: usize,
    row: usize,
    rows: usize,
    header: bool,
}

/// Paints one table cell: text aligned inside its grid column, with grid lines.
fn cell_el(
    cell: &Cell,
    slot: CellSlot,
    alignment: ColumnAlign,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
) -> El {
    let font = if slot.header {
        table_head_font(scale)
    } else {
        body_font(scale)
    };
    // Border sides run top, right, bottom, left; the container draws the outer frame.
    let border = [
        0.0,
        if slot.column + 1 < slot.columns {
            BORDER_WIDTH
        } else {
            0.0
        },
        if slot.row + 1 < slot.rows {
            BORDER_WIDTH
        } else {
            0.0
        },
        0.0,
    ];
    let style = text(cell.text.as_str())
        .role(if slot.header { "columnheader" } else { "cell" })
        .row_index(slot.row + 1)
        .column_index(slot.column + 1)
        .font(font)
        .color(t.text)
        .wrap()
        .align(rune_align(alignment))
        .spans(rune_spans(&cell.spans, link))
        .span_boxes(rune_code_boxes(&cell.spans, t))
        .text_decorations(rune_decorations(&cell.spans))
        .px(CELL_PAD_X)
        .py(CELL_PAD_Y)
        .border_sides(border, t.card_border);
    if slot.header { style.fill(t.bg) } else { style }
}

/// Maximum width of the readable page column, in points.
const PAGE_WIDTH: f32 = 800.0;
/// Page column horizontal padding, in points.
const PAGE_PAD_X: f32 = 24.0;
/// Page column vertical padding, in points.
const PAGE_PAD_Y: f32 = 16.0;
/// Vertical gap between display items, in points.
const ITEM_GAP: f32 = 6.0;
/// How much one nesting level indents, in points.
const INDENT: f32 = 20.0;
/// Table cell horizontal padding, in points.
const CELL_PAD_X: f32 = 10.0;
/// Table cell vertical padding, in points.
const CELL_PAD_Y: f32 = 6.0;
/// Code box horizontal padding, in points.
const CODE_PAD_X: f32 = 12.0;
/// Code box vertical padding, in points.
const CODE_PAD_Y: f32 = 10.0;
/// Width of card borders and table grid lines, in points.
const BORDER_WIDTH: f32 = 1.0;
/// Corner radius shared by the table and code boxes, in points.
const CARD_RADIUS: f32 = 6.0;
/// Inline code chip horizontal padding, in points.
const INLINE_CODE_PAD_X: f32 = 4.0;
/// Inline code chip vertical padding, in points.
const INLINE_CODE_PAD_Y: f32 = 1.0;
/// Inline code chip corner radius, in points.
const INLINE_CODE_RADIUS: f32 = 4.0;
/// Font scale change per Ctrl + wheel notch: a small 5% step.
const FONT_ZOOM_STEP: f32 = 0.05;
/// Smallest text zoom, in steps: 50%.
const MIN_FONT_ZOOM_STEPS: i32 = -10;
/// Largest text zoom, in steps: 300%.
const MAX_FONT_ZOOM_STEPS: i32 = 40;
/// Pixel-precise scroll points that count as one wheel notch for text zoom.
const WHEEL_NOTCH_POINTS: f32 = 40.0;
/// Pixel-precise magnify delta (`dy / 200`) equivalent to one wheel notch.
const WHEEL_NOTCH_MAGNIFY_DELTA: f32 = 0.2;
/// Rune's theme with Nagira's washed-out white text in dark mode.
fn theme(dark: bool) -> tok::Theme {
    let mut t = tok::theme(dark);
    if dark {
        t.text = dark_text();
    }
    t
}

/// Dark-mode text color, matched to the reference app's softened white.
fn dark_text() -> rune::Color {
    rune::Color::srgb(0xbb_be_bf)
}

/// Font stack for body, heading, and table text; code stays monospace.
const UI_FONT_FAMILY: tok::Family = tok::Family::Named(
    "-apple-system, BlinkMacSystemFont, 'Segoe WPC', 'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif",
);
/// Line height multiple: Rune's 1.25 default plus 0.20 extra spacing.
const UI_LINE_HEIGHT: f32 = 1.45;
/// Weight for headings and table headers.
const BOLD_WEIGHT: f32 = 600.0;
/// Table header font size in points at 100% zoom.
const TABLE_HEAD_SIZE: f32 = 13.0;
/// Line height in points for a font size.
const fn line_height(size: f32) -> f32 {
    size * UI_LINE_HEIGHT
}

/// A text style at `scale`, keeping the shared line-height ratio.
fn text_style(size: f32, weight: f32, family: tok::Family, scale: f32) -> tok::TextStyle {
    let size = size * scale;
    tok::TextStyle::new(size, weight)
        .family(family)
        .lh(line_height(size))
}

/// Body typography at a font scale.
fn body_font(scale: f32) -> tok::TextStyle {
    text_style(type_::BODY.size, type_::BODY.weight, UI_FONT_FAMILY, scale)
}

/// Header cell typography at a font scale.
fn table_head_font(scale: f32) -> tok::TextStyle {
    text_style(TABLE_HEAD_SIZE, BOLD_WEIGHT, UI_FONT_FAMILY, scale)
}

/// Code block typography at a font scale.
fn code_font(scale: f32) -> tok::TextStyle {
    text_style(
        type_::BODY.size,
        type_::BODY.weight,
        tok::Family::Mono,
        scale,
    )
}

/// Heading size in points at 100% zoom.
fn heading_size(level: u8) -> f32 {
    match level {
        1 => 28.0,
        2 => 23.0,
        3 => 19.0,
        4 => 16.5,
        5 => 14.5,
        _ => type_::BODY.size,
    }
}

/// The font of a row's role at a font scale: heading sizes per level and body.
fn font(role: Role, scale: f32) -> tok::TextStyle {
    match role {
        Role::Heading(level) => text_style(heading_size(level), BOLD_WEIGHT, UI_FONT_FAMILY, scale),
        _ => body_font(scale),
    }
}

/// Maps a table column's alignment to Rune's horizontal text alignment.
fn rune_align(alignment: ColumnAlign) -> Align {
    match alignment {
        ColumnAlign::Left => Align::Start,
        ColumnAlign::Center => Align::Center,
        ColumnAlign::Right => Align::End,
    }
}

/// Maps the display spans to Rune's decoration spans.
fn rune_spans(spans: &[Span], link: rune::Color) -> Vec<rune::Span> {
    spans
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

/// Maps inline code spans to padded, bordered chips matching the code block cards.
fn rune_code_boxes<'a>(
    spans: &'a [Span],
    t: &tok::Theme,
) -> impl Iterator<Item = (std::ops::Range<usize>, SpanBox)> + 'a {
    let chip = SpanBox::new()
        .bg(t.card)
        .border(t.card_border, BORDER_WIDTH)
        .pad_x(INLINE_CODE_PAD_X, INLINE_CODE_PAD_X)
        .pad_y(INLINE_CODE_PAD_Y, INLINE_CODE_PAD_Y)
        .radius(INLINE_CODE_RADIUS);
    spans
        .iter()
        .filter(|span| span.style == Style::Code)
        .map(move |span| (span.range.start as usize..span.range.end as usize, chip))
}

/// Maps strikethrough spans to Rune's text decorations.
fn rune_decorations(spans: &[Span]) -> impl Iterator<Item = rune::TextDecoration> + '_ {
    spans
        .iter()
        .filter(|span| span.style == Style::Strikethrough)
        .map(|span| {
            rune::TextDecoration::new(
                span.range.start as usize..span.range.end as usize,
                rune::DecorationLine::Strikethrough,
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_markdown::parse;
    use rune::{Env, Mods, Runtime};

    fn state_of(markdown: &str) -> State {
        State::new(nagira_render::items(&parse(markdown)))
    }

    fn env() -> Env {
        Env {
            system_dark: false,
            scale: 2.0,
        }
    }

    #[test]
    fn the_view_builds_and_frames_a_document() {
        let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        assert!(rt.find("doc").is_some());
    }

    #[test]
    fn an_empty_document_still_frames() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
    }

    #[test]
    fn a_table_renders_as_an_aligned_grid_with_header_and_body_cells() {
        let markdown = "| Name | Score | Note |\n| :--- | :---: | ---: |\n| alpha | 1 | first |\n| beta | 20 | second |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let table = elements
            .iter()
            .find(|e| e.role == "table")
            .expect("a table element");
        let headers: Vec<_> = elements
            .iter()
            .filter(|e| e.role == "columnheader")
            .collect();
        let cells: Vec<_> = elements.iter().filter(|e| e.role == "cell").collect();
        assert_eq!(
            headers
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>(),
            ["Name", "Score", "Note"]
        );
        assert_eq!(cells.len(), 6);
        // Headers are bold; body cells are regular.
        for header in &headers {
            let style = header.text_style.as_ref().expect("header text style");
            assert_eq!(style.weight, 600.0);
        }
        for cell in &cells {
            let style = cell.text_style.as_ref().expect("cell text style");
            assert_eq!(style.weight, 400.0);
        }
        // Every cell lies inside the table, and columns share left edges and widths.
        for cell in headers.iter().chain(cells.iter()) {
            assert!(cell.rect[0] >= table.rect[0], "cell left of table");
            assert!(
                cell.rect[0] + cell.rect[2] <= table.rect[0] + table.rect[2],
                "cell right of table"
            );
        }
        let by_text = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref() == Some(text))
                .unwrap_or_else(|| panic!("missing cell {text}"))
        };
        for (top, bottom) in [("Name", "alpha"), ("Score", "1"), ("Note", "first")] {
            let a = by_text(top).rect;
            let b = by_text(bottom).rect;
            assert_eq!(a[0], b[0], "column left edges align: {top} / {bottom}");
            assert_eq!(a[2], b[2], "column widths align: {top} / {bottom}");
            assert!(a[1] < b[1], "body row sits below the header: {top}");
        }
        // Cells in the same row share a top edge and height.
        let name = by_text("Name").rect;
        let score = by_text("Score").rect;
        let note = by_text("Note").rect;
        assert_eq!(name[1], score[1]);
        assert_eq!(name[1], note[1]);
        assert_eq!(name[3], score[3]);
        assert_eq!(name[3], note[3]);
    }

    #[test]
    fn the_document_column_stays_at_page_width_and_centers_in_a_wide_window() {
        let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (1600.0, 800.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let doc = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("doc"))
            .expect("doc column");
        assert!(
            (doc.rect[2] - PAGE_WIDTH).abs() <= 0.5,
            "doc width {} should be {PAGE_WIDTH}",
            doc.rect[2]
        );
        let left = doc.rect[0];
        let right = 1600.0 - (doc.rect[0] + doc.rect[2]);
        assert!(
            (left - right).abs() <= 0.5,
            "page margins {left} and {right} should match"
        );
    }

    #[test]
    fn long_table_cell_text_wraps_inside_the_page_instead_of_widening_the_table() {
        let markdown = "| Short | Long | Number |\n| --- | :--- | ---: |\n| a | This is a long cell with many words that should wrap onto several lines inside its column instead of pushing the table off the side of the window. | 123 |\n| b | short | 4 |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (480.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let doc = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("doc"))
            .expect("doc column");
        let table = elements
            .iter()
            .find(|e| e.role == "table")
            .expect("a table element");
        assert!(
            table.rect[0] + table.rect[2] <= doc.rect[0] + doc.rect[2] + 0.5,
            "table extends past the document column"
        );
        let header = elements
            .iter()
            .find(|e| e.role == "columnheader")
            .expect("a header cell");
        let long = elements
            .iter()
            .find(|e| {
                e.role == "cell" && e.text.as_deref().is_some_and(|t| t.starts_with("This is"))
            })
            .expect("the long cell");
        assert!(
            long.rect[3] > header.rect[3],
            "wrapped cell height {} should exceed one line {}",
            long.rect[3],
            header.rect[3]
        );
        assert!(
            long.rect[0] + long.rect[2] <= table.rect[0] + table.rect[2] + 0.5,
            "wrapped cell spills past the table"
        );
    }

    #[test]
    fn code_blocks_render_in_a_bordered_box_and_wrap_long_lines() {
        let markdown = "```rust\nfn main() { println!(\"a long line of code that has to wrap inside the box instead of spilling past its border\"); }\n```\n";
        let mut rt = Runtime::new(state_of(markdown), view, (400.0, 300.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let theme = tok::theme(false);
        let code = elements
            .iter()
            .find(|e| e.role == "code")
            .expect("code box");
        let text = elements
            .iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("fn main")))
            .expect("code text");
        assert_eq!(code.fill, theme.card);
        assert_eq!(code.border_color, Some(theme.card_border));
        assert!(code.radius > 0.0, "code box should have rounded corners");
        assert!(
            code.inset[0] > 0.0 && code.inset[1] > 0.0,
            "code box padding"
        );
        assert!(text.wrap, "code text should wrap");
        assert!(text.rect[0] >= code.rect[0] + code.inset[0] - 0.5);
        assert!(text.rect[1] >= code.rect[1] + code.inset[1] - 0.5);
        assert!(
            text.rect[0] + text.rect[2] <= code.rect[0] + code.rect[2] + 0.5,
            "code text spills past its box"
        );
        let line_height = text
            .text_style
            .as_ref()
            .expect("code text style")
            .line_height;
        assert!(
            text.rect[3] > line_height * 1.5,
            "wrapped code height {} should span several lines of {}",
            text.rect[3],
            line_height
        );
        assert_eq!(text.text_color, Some(theme.text));
    }

    #[test]
    fn soft_line_breaks_in_prose_reflow_on_one_line() {
        let markdown = "one\ntwo\nthree\n\n- item\n  wrapped\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let find = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref() == Some(text))
                .unwrap_or_else(|| panic!("missing text {text}"))
        };
        for text in ["one two three", "• item wrapped"] {
            let paragraph = find(text);
            let height = paragraph
                .text_style
                .as_ref()
                .expect("text style")
                .line_height;
            assert!(
                paragraph.rect[3] <= height * 1.5,
                "{text}: wrapped text should fit one line, height {} vs line {height}",
                paragraph.rect[3]
            );
        }
    }

    #[test]
    fn inline_code_renders_as_monospace_chips_in_rows_and_table_cells() {
        let markdown = "Use `inline` now.\n\n| Name |\n| --- |\n| `cell` |\n";
        let close = |a: rune::Color, b: rune::Color| {
            let (a, b) = (a.premul_srgb(1.0), b.premul_srgb(1.0));
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
        };
        assert_ne!(
            theme(false).card,
            theme(true).card,
            "light and dark card fills differ"
        );

        for dark in [false, true] {
            let mut rt = Runtime::new(
                state_of(markdown),
                view,
                (600.0, 400.0),
                Env {
                    system_dark: dark,
                    scale: 2.0,
                },
            );
            rt.frame(0.0);
            let t = theme(dark);
            let elements = rt.elements();
            let paragraph = elements
                .iter()
                .position(|e| e.text.as_deref() == Some("Use inline now."))
                .expect("paragraph text");
            let cell = elements
                .iter()
                .position(|e| e.role == "cell" && e.text.as_deref() == Some("cell"))
                .expect("table cell");

            let snapshot = rt.frame_snapshot(0.0).snapshot;
            let commands = &snapshot.commands;
            for (kind, index, code) in [("paragraph", paragraph, 4..10), ("cell", cell, 0..4)] {
                let runs: Vec<_> = commands
                    .iter()
                    .filter_map(|cmd| match cmd {
                        rune::PaintCommand::Text(run)
                            if run.element_index == Some(index)
                                && run.bytes.start < code.end
                                && code.start < run.bytes.end =>
                        {
                            Some(run)
                        }
                        _ => None,
                    })
                    .collect();
                assert!(!runs.is_empty(), "{kind}: no shaped runs over inline code");
                for run in &runs {
                    assert_eq!(
                        run.style.family,
                        tok::Family::Mono,
                        "{kind}: inline code must be monospace"
                    );
                }

                let chip = commands
                    .iter()
                    .find_map(|cmd| match cmd {
                        rune::PaintCommand::Fill {
                            element_index: Some(idx),
                            role,
                            shape,
                            color,
                            text_bytes: Some(bytes),
                            ..
                        } if *idx == index
                            && *role == "span_background"
                            && *bytes == code
                            && close(*color, t.card) =>
                        {
                            Some(*shape)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{kind}: missing inline code background"));
                assert!(
                    chip.radii
                        .iter()
                        .all(|r| (r - INLINE_CODE_RADIUS).abs() < 1e-3),
                    "{kind}: chip radii {:?} should be {INLINE_CODE_RADIUS}",
                    chip.radii
                );
                let bordered = commands.iter().any(|cmd| match cmd {
                    rune::PaintCommand::Border {
                        element_index: Some(idx),
                        shape,
                        widths,
                        color,
                        ..
                    } => {
                        *idx == index
                            && *shape == chip
                            && close(*color, t.card_border)
                            && widths.iter().all(|w| (w - BORDER_WIDTH).abs() < 1e-3)
                    }
                    _ => false,
                });
                assert!(bordered, "{kind}: missing inline code border");
            }
        }
    }

    #[test]
    fn theme_follows_the_system_dark_setting() {
        let markdown = "body\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let light = theme(false);
        let dark = theme(true);
        let assert_theme = |elements: &[rune::ElementInfo], t: &tok::Theme| {
            let app = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("app"))
                .expect("app root");
            let body = elements
                .iter()
                .find(|e| e.text.as_deref() == Some("body"))
                .expect("body text");
            let code = elements
                .iter()
                .find(|e| e.role == "code")
                .expect("code box");
            let table = elements.iter().find(|e| e.role == "table").expect("table");
            assert_eq!(app.fill, t.bg, "window background");
            assert_eq!(body.text_color, Some(t.text), "body text color");
            assert_eq!(code.fill, t.card, "code box fill");
            assert_eq!(code.border_color, Some(t.card_border), "code box border");
            assert_eq!(table.fill, t.card, "table fill");
        };
        let elements = rt.elements();
        assert_theme(&elements, &light);
        rt.set_system_dark(true);
        settle(&mut rt);
        let elements = rt.elements();
        assert_theme(&elements, &dark);
        rt.set_system_dark(false);
        settle(&mut rt);
        let elements = rt.elements();
        assert_theme(&elements, &light);
    }

    #[test]
    fn ui_text_uses_the_requested_font_stack_and_code_stays_monospace() {
        let expected = tok::Family::Named(
            "-apple-system, BlinkMacSystemFont, 'Segoe WPC', 'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif",
        );
        assert_eq!(UI_FONT_FAMILY, expected);
        assert_eq!(body_font(1.0).family, expected);
        assert_eq!(table_head_font(1.0).family, expected);
        for level in 1..=6 {
            assert_eq!(
                font(Role::Heading(level), 1.0).family,
                expected,
                "heading {level}"
            );
        }
        assert_eq!(font(Role::Paragraph, 1.0).family, expected);
        assert_eq!(
            code_font(1.0).family,
            tok::Family::Mono,
            "code stays monospace"
        );
    }

    #[test]
    fn dark_text_matches_the_washed_out_reference_color() {
        assert_eq!(dark_text(), rune::Color::srgb_u8(187, 190, 191));
        assert_eq!(theme(true).text, dark_text(), "dark theme text");
        assert_eq!(
            theme(false).text,
            tok::theme(false).text,
            "light theme text is unchanged"
        );
        let markdown = "# Title\n\nbody\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
        let mut rt = Runtime::new(
            state_of(markdown),
            view,
            (600.0, 400.0),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        rt.frame(0.0);
        let elements = rt.elements();
        let text_color = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .text_color
        };
        for text in ["Title", "body", "code", "a", "1"] {
            assert_eq!(text_color(text), Some(dark_text()), "dark text {text}");
        }
    }

    #[test]
    fn ui_text_line_height_adds_extra_spacing_over_rune_default() {
        let ratio = |style: tok::TextStyle| style.line_height / style.size;
        for scale in [0.5, 1.0, 1.5, 3.0] {
            assert!((ratio(body_font(scale)) - 1.45).abs() < 1e-4, "body");
            assert!(
                (ratio(table_head_font(scale)) - 1.45).abs() < 1e-4,
                "table head"
            );
            assert!((ratio(code_font(scale)) - 1.45).abs() < 1e-4, "code");
            for level in 1..=6 {
                let style = font(Role::Heading(level), scale);
                assert!(
                    (ratio(style) - 1.45).abs() < 1e-4,
                    "heading {level}: {}",
                    ratio(style)
                );
            }
            assert!(
                (ratio(font(Role::Paragraph, scale)) - 1.45).abs() < 1e-4,
                "paragraph"
            );
        }

        let markdown = "# Title\n\nbody\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
        let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
        rt.frame(0.0);
        let elements = rt.elements();
        let line_height_of = |text: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .text_style
                .as_ref()
                .unwrap_or_else(|| panic!("missing style for {text}"))
                .line_height
        };
        for (text, expected) in [
            ("Title", 28.0 * 1.45),
            ("body", 13.0 * 1.45),
            ("code", 13.0 * 1.45),
            ("a", 13.0 * 1.45),
            ("1", 13.0 * 1.45),
        ] {
            let actual = line_height_of(text);
            assert!(
                (actual - expected).abs() < 0.01,
                "{text}: line height {actual} should be {expected}"
            );
        }
    }

    const ZOOM_MARKDOWN: &str =
        "# Heading\n\nbody\n\n```\ncode\n```\n\n| Header | Value |\n| --- | --- |\n| cell | 42 |\n";

    fn zoom_runtime() -> Runtime<State> {
        let mut rt = Runtime::new(state_of(ZOOM_MARKDOWN), view, (600.0, 600.0), env());
        rt.frame(0.0);
        rt.pointer_move(200.0, 100.0);
        rt
    }

    fn sizes(rt: &Runtime<State>) -> Vec<(f32, f32)> {
        let elements = rt.elements();
        ["Heading", "body", "code", "Header", "cell", "42"]
            .iter()
            .map(|text| {
                let style = elements
                    .iter()
                    .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(*text)))
                    .unwrap_or_else(|| panic!("missing text {text}"))
                    .text_style
                    .as_ref()
                    .unwrap_or_else(|| panic!("missing style for {text}"));
                (style.size, style.line_height)
            })
            .collect()
    }

    fn assert_scaled(actual: &[(f32, f32)], base: &[(f32, f32)], scale: f32) {
        for ((size, line), (base_size, base_line)) in actual.iter().zip(base) {
            let expected = base_size * scale;
            assert!(
                (size - expected).abs() < 1e-3,
                "font size {size} should be {expected}"
            );
            let expected_line = base_line * scale;
            assert!(
                (line - expected_line).abs() < 1e-3,
                "line height {line} should be {expected_line}"
            );
        }
    }

    #[test]
    fn ctrl_wheel_magnification_zooms_all_text_in_five_percent_steps() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        for (size, _) in &base {
            assert!(*size == 13.0 || *size == 28.0, "base size {size}");
        }
        rt.magnify_event(
            MagnifyEvent::new(0.2)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(1.0)),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.05);
        rt.magnify_event(
            MagnifyEvent::new(-1.0 / 6.0)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(-1.0)),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
        assert_eq!(rt.state.font_steps, 0);
    }

    #[test]
    fn ctrl_wheel_events_zoom_when_they_arrive_as_plain_wheel() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        rt.wheel_event(
            WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl)
                .precise(true),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.05);
        rt.wheel_event(
            WheelEvent::new(0.0, -WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl)
                .ticks(Some(-1.0)),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);

        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            ..Mods::default()
        };
        rt.wheel_event(
            WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl_alt)
                .precise(true),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
    }

    #[test]
    fn plain_wheel_scrolls_and_ctrl_wheel_anchors_the_viewport_center() {
        let markdown = format!(
            "{ZOOM_MARKDOWN}\n{}",
            (0..80).map(|i| format!("line {i}\n\n")).collect::<String>()
        );
        let state = State::new(nagira_render::items(&parse(&markdown)));
        let mut rt = Runtime::new(state, view, (480.0, 240.0), env());
        rt.frame(0.0);
        settle(&mut rt);
        rt.pointer_move(200.0, 100.0);
        // A plain wheel scrolls the document.
        let before = rt.state.scroll_y;
        rt.wheel_event(WheelEvent::new(0.0, -120.0).at(200.0, 100.0).precise(true));
        settle(&mut rt);
        assert!(
            (rt.state.scroll_y - before).abs() > 1.0,
            "plain wheel should scroll: {before} -> {}",
            rt.state.scroll_y
        );
        // Ctrl+wheel zooms and keeps the viewport center anchored, so the text in the middle of
        // the screen stays put: the scroll offset grows by `r * scroll + (r - 1) * h / 2`.
        let scroll_before = rt.state.scroll_y;
        let viewport_h = rt.state.viewport_h;
        let before_zoom = sizes(&rt);
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        rt.wheel_event(
            WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
                .at(200.0, 100.0)
                .mods(ctrl)
                .precise(true),
        );
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &before_zoom, 1.05);
        let r = 1.0 + FONT_ZOOM_STEP;
        let expected = r * scroll_before + (r - 1.0) * viewport_h / 2.0;
        assert!(
            (rt.state.scroll_y - expected).abs() < 1.0,
            "Ctrl+wheel should anchor the viewport center: {} -> {} (expected {expected})",
            scroll_before,
            rt.state.scroll_y
        );
    }

    #[test]
    fn pixel_precise_ctrl_scroll_accumulates_into_small_steps() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        let scroll = |rt: &mut Runtime<State>, delta: f32| {
            rt.magnify_event(MagnifyEvent::new(delta).at(200.0, 100.0).wheel(true));
        };
        for _ in 0..3 {
            scroll(&mut rt, 0.05);
        }
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
        scroll(&mut rt, 0.05);
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.05);
        for _ in 0..4 {
            scroll(&mut rt, -0.05);
        }
        settle(&mut rt);
        assert_scaled(&sizes(&rt), &base, 1.0);
    }

    #[test]
    fn font_zoom_clamps_to_its_limits() {
        let mut rt = zoom_runtime();
        let base = sizes(&rt);
        let notch = |rt: &mut Runtime<State>, ticks: f32| {
            rt.magnify_event(
                MagnifyEvent::new(0.2)
                    .at(200.0, 100.0)
                    .wheel(true)
                    .ticks(Some(ticks)),
            );
        };
        notch(&mut rt, 100.0);
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, MAX_FONT_ZOOM_STEPS);
        assert_scaled(&sizes(&rt), &base, 3.0);
        notch(&mut rt, -100.0);
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, MIN_FONT_ZOOM_STEPS);
        assert_scaled(&sizes(&rt), &base, 0.5);
        notch(&mut rt, -MIN_FONT_ZOOM_STEPS as f32);
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, 0);
        assert_scaled(&sizes(&rt), &base, 1.0);
    }

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md")
    }

    fn has_text(rt: &Runtime<State>, text: &str) -> bool {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(text))
    }

    #[test]
    fn a_dropped_file_opens_it_and_names_the_window() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
        assert_eq!(rt.window_title(), None, "no title before anything opens");
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(
            has_text(&rt, "Nagira sample"),
            "the dropped file is rendered"
        );
        assert_eq!(
            rt.window_title(),
            Some(format!("Nagira — {}", fixture().display()).as_str()),
            "the title names the dropped file"
        );
    }

    #[test]
    fn a_dropped_file_replaces_the_open_document() {
        let mut rt = Runtime::new(
            state_of("# Zebra title\n\nzebra body\n"),
            view,
            (480.0, 320.0),
            env(),
        );
        rt.frame(0.0);
        assert!(has_text(&rt, "Zebra title"));
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(
            has_text(&rt, "Nagira sample"),
            "the dropped file replaces the document"
        );
        assert!(!has_text(&rt, "Zebra title"), "the old document is gone");
    }

    #[test]
    fn a_failed_drop_keeps_the_current_document_and_title() {
        let mut rt = Runtime::new(state_of("# Zebra title\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.drop_files(
            vec![PathBuf::from("does/not/exist.md")],
            Some((200.0, 100.0)),
        );
        settle(&mut rt);
        assert!(
            has_text(&rt, "Zebra title"),
            "a failed load keeps the document"
        );
        assert_eq!(rt.window_title(), None, "a failed load keeps the title");
    }

    #[test]
    fn several_dropped_files_open_the_first_one() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.drop_files(
            vec![fixture(), PathBuf::from("does/not/exist.md")],
            Some((200.0, 100.0)),
        );
        settle(&mut rt);
        assert!(has_text(&rt, "Nagira sample"), "the first file opens");
        assert_eq!(
            rt.window_title(),
            Some(format!("Nagira — {}", fixture().display()).as_str())
        );
    }

    #[test]
    fn an_empty_drop_changes_nothing() {
        let mut rt = Runtime::new(state_of("# Zebra title\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.drop_files(vec![], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(has_text(&rt, "Zebra title"));
        assert_eq!(rt.window_title(), None);
    }

    #[test]
    fn a_drop_keeps_the_text_zoom() {
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.magnify_event(
            MagnifyEvent::new(0.2)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(1.0)),
        );
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, 1);
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert_eq!(rt.state.font_steps, 1, "the zoom survives the drop");
        let size_of = |text: &str| {
            rt.elements()
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .text_style
                .as_ref()
                .unwrap_or_else(|| panic!("missing style for {text}"))
                .size
        };
        assert!(
            (size_of("Nagira sample") - 28.0 * 1.05).abs() < 1e-3,
            "heading zooms with the text"
        );
        assert!(
            (size_of("A paragraph") - 13.0 * 1.05).abs() < 1e-3,
            "body zooms with the text"
        );
    }

    #[test]
    fn a_drop_starts_the_new_document_at_the_top() {
        let long = format!(
            "# Head\n\n{}",
            (0..200)
                .map(|i| format!("line {i}\n\n"))
                .collect::<String>()
        );
        let mut rt = Runtime::new(state_of(&long), view, (480.0, 240.0), env());
        rt.frame(0.0);
        settle(&mut rt);
        rt.pointer_move(200.0, 100.0);
        let scrolled_of = |rt: &Runtime<State>, text: &str| {
            rt.elements()
                .iter()
                .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
                .unwrap_or_else(|| panic!("missing text {text}"))
                .scrolled[1]
        };
        for _ in 0..10 {
            rt.wheel_event(WheelEvent::new(0.0, -120.0).at(200.0, 100.0).precise(true));
            settle(&mut rt);
        }
        assert!(
            scrolled_of(&rt, "line 0") > 0.0,
            "the old document is scrolled down"
        );
        rt.drop_files(vec![fixture()], Some((200.0, 100.0)));
        settle(&mut rt);
        assert!(
            scrolled_of(&rt, "Nagira sample") <= 0.0,
            "the new document starts at its top"
        );
    }

    /// Runs frames until Rune's colour crossfade and entrance tracks land.
    fn settle(rt: &mut Runtime<State>) {
        rt.frame(1.0 / 120.0);
        let mut frames = 0;
        while frames < 240 && rt.frame(1.0 / 120.0) {
            frames += 1;
        }
    }
}
