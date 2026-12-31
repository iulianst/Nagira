//! Colors, fonts and the small shared pieces the views are built from.

use crate::view::options::CHOICE_HEIGHT;
use nagira_render::{CodeKind, Role};
use rune::tok::{self, type_};
use rune::{Color, Cursor, El, Icon, el, icon, row, text};

/// A scrim over the whole window, dimming it, with `card` centered on it.
pub(crate) fn scrim(key: &str, card: El) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rune::Color::BLACK.alpha(SCRIM_ALPHA))
        .center()
        .child(card)
}

/// A text button in the settings dialog, filled with the accent when it is the current choice. The
/// caller sets its width.
pub(crate) fn choice(
    key: String,
    label: String,
    selected: bool,
    link: rune::Color,
    t: &tok::Theme,
) -> El {
    let (fill, label_ink) = if selected {
        (link, rune::Color::WHITE)
    } else {
        (t.control_track, t.text)
    };
    el().key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(CHOICE_HEIGHT)
        .radius(PANEL_RADIUS)
        .center()
        .fill(fill)
        .hover(t.hover)
        .press(t.press)
        .child(text(label).font(type_::BODY).color(label_ink))
}

/// A square icon button: the glyph tinted with the theme text, pressable and focusable.
pub(crate) fn icon_button(
    key: impl Into<String>,
    glyph: &'static Icon,
    label: impl Into<String>,
    t: &tok::Theme,
) -> El {
    el().key(key.into())
        .role("button")
        .label(label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(ICON_BUTTON, ICON_BUTTON)
        .radius(PANEL_RADIUS)
        .center()
        .hover(t.hover)
        .press(t.press)
        .child(icon(glyph, ICON_SIZE).color(t.text))
}

/// A button of the toolbar with an icon and its name.
pub(crate) fn text_button(
    key: &'static str,
    glyph: &'static Icon,
    name: String,
    t: &tok::Theme,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.clone())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(ICON_BUTTON)
        .px(TEXT_BUTTON_PAD)
        .gap(TEXT_BUTTON_PAD)
        .radius(PANEL_RADIUS)
        .items_center()
        .hover(t.hover)
        .press(t.press)
        .child(icon(glyph, ICON_SIZE).color(t.text))
        .child(text(name).font(toolbar_font()).color(t.text))
}

/// `button`, marked when what it stands for is on.
pub(crate) fn marked(button: El, is_on: bool, t: &tok::Theme) -> El {
    let button = button.checked(is_on);
    if is_on {
        button.fill(t.control_track)
    } else {
        button
    }
}

/// The highlight under selected document text: a lighter gray, taken from the text color so it is
/// light on the dark theme and dark-gray-tinted on the light one.
pub(crate) fn selection_fill(t: &tok::Theme) -> rune::Color {
    t.text.alpha(SELECTION_ALPHA)
}

/// The color of text that is not in a quote, or is. In the dark theme, the gray of Rune is close to the color of the text.
pub(crate) fn text_color(is_quoted: bool, t: &tok::Theme) -> Color {
    if !is_quoted {
        t.text
    } else if is_dark_theme(t) {
        t.bg.mix(t.text_secondary, QUOTE_TEXT_SHARE_DARK)
    } else {
        t.text_secondary
    }
}

/// The color of the bar beside a quote. It is opaque: the bars of rows below each other overlap a little.
pub(crate) fn quote_bar_color(t: &tok::Theme) -> Color {
    let share = if is_dark_theme(t) {
        QUOTE_BAR_SHARE_DARK
    } else {
        QUOTE_BAR_SHARE_LIGHT
    };
    t.bg.mix(text_color(true, t), share)
}

/// The color of a part of code on a card.
pub(crate) fn code_color(kind: CodeKind, t: &tok::Theme) -> Color {
    let (light, dark) = match kind {
        CodeKind::Comment => (0x5b_5e_63, 0x9b_9e_a5),
        CodeKind::Keyword => (0x61_15_97, 0xb8_8e_e8),
        CodeKind::String => (0x20_6b_38, 0x86_d7_97),
        CodeKind::Constant => (0x75_35_15, 0xe8_99_60),
        CodeKind::Function => (0x14_5d_b8, 0x8b_bf_f6),
        CodeKind::Type => (0x01_65_69, 0x8a_db_db),
    };
    Color::srgb(if is_dark_theme(t) { dark } else { light })
}

/// Whether `t` is a dark theme: one with text that is lighter than what is behind it. Rune's theme does not say it.
pub(crate) fn is_dark_theme(t: &tok::Theme) -> bool {
    let light = |color: Color| color.r + color.g + color.b;
    light(t.text) > light(t.bg)
}

/// Width of card borders and table grid lines, in points.
pub(crate) const BORDER_WIDTH: f32 = 1.0;

/// Horizontal padding inside the panel and its toolbar, in points.
pub(crate) const PANEL_PAD_X: f32 = 10.0;

/// Vertical padding of the toolbars and the panel, in points.
pub(crate) const PANEL_PAD_Y: f32 = 3.0;

/// Side of a square icon button, in points.
pub(crate) const ICON_BUTTON: f32 = 24.0;

/// Width of the button that opens the list of the button beside it, in points.
pub(crate) const LIST_BUTTON_WIDTH: f32 = 16.0;

/// Space beside the icon and the name of a button with both, and between them, in points.
const TEXT_BUTTON_PAD: f32 = 6.0;

/// Size of the text in the toolbars, in points.
const TOOLBAR_TEXT: f32 = 12.0;

/// Side of the glyph drawn inside an icon button, in points.
pub(crate) const ICON_SIZE: f32 = 15.0;

/// Corner radius shared by the panel buttons and file rows, in points.
pub(crate) const PANEL_RADIUS: f32 = 5.0;

/// Opacity of the selection highlight in the document, over the text color.
pub(crate) const SELECTION_ALPHA: f32 = 0.16;

/// How far the color of text in a quote is from the background in the dark theme, on the way to the gray of Rune.
const QUOTE_TEXT_SHARE_DARK: f32 = 0.8;

/// How far the color of the bar beside a quote is from the background, on the way to the color of the text in the quote.
/// The two themes differ, as the colors are mixed in linear light.
const QUOTE_BAR_SHARE_LIGHT: f32 = 0.5;
const QUOTE_BAR_SHARE_DARK: f32 = 0.2;

/// Space between the choices in a row, in points.
pub(crate) const CHOICE_GAP: f32 = 8.0;

/// Opacity of the black scrim behind the settings dialog.
pub(crate) const SCRIM_ALPHA: f32 = 0.45;

/// Rune's theme with Nagira's washed-out white text in dark mode.
pub(crate) fn theme(dark: bool) -> tok::Theme {
    let mut t = tok::theme(dark);
    if dark {
        t.text = dark_text();
    }
    t
}

/// Dark-mode text color, matched to the reference app's softened white.
pub(crate) fn dark_text() -> rune::Color {
    rune::Color::srgb(0xbb_be_bf)
}

/// Font stack for body, heading, and table text; code stays monospace.
pub(crate) const UI_FONT_FAMILY: tok::Family = tok::Family::Named(
    "-apple-system, BlinkMacSystemFont, 'Segoe WPC', 'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif",
);

/// Line height multiple: Rune's 1.25 default plus 0.20 extra spacing.
pub(crate) const UI_LINE_HEIGHT: f32 = 1.45;

/// Weight for headings and table headers.
pub(crate) const BOLD_WEIGHT: f32 = 600.0;

/// Table header font size in points at 100% zoom.
pub(crate) const TABLE_HEAD_SIZE: f32 = 13.0;

/// Line height in points for a font size.
pub(crate) const fn line_height(size: f32) -> f32 {
    size * UI_LINE_HEIGHT
}

/// A text style at `scale`, keeping the shared line-height ratio.
pub(crate) fn text_style(
    size: f32,
    weight: f32,
    family: tok::Family,
    scale: f32,
) -> tok::TextStyle {
    let size = size * scale;
    tok::TextStyle::new(size, weight)
        .family(family)
        .lh(line_height(size))
}

/// Body typography at a font scale.
pub(crate) fn body_font(scale: f32) -> tok::TextStyle {
    text_style(type_::BODY.size, type_::BODY.weight, UI_FONT_FAMILY, scale)
}

/// Typography of the toolbars, in the font of the page.
pub(crate) fn toolbar_font() -> tok::TextStyle {
    text_style(TOOLBAR_TEXT, type_::BODY.weight, UI_FONT_FAMILY, 1.0)
}

/// Header cell typography at a font scale.
pub(crate) fn table_head_font(scale: f32) -> tok::TextStyle {
    text_style(TABLE_HEAD_SIZE, BOLD_WEIGHT, UI_FONT_FAMILY, scale)
}

/// Code block typography at a font scale.
pub(crate) fn code_font(scale: f32) -> tok::TextStyle {
    text_style(
        type_::BODY.size,
        type_::BODY.weight,
        tok::Family::Mono,
        scale,
    )
}

/// Heading size in points at 100% zoom.
pub(crate) fn heading_size(level: u8) -> f32 {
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
pub(crate) fn font(role: Role, scale: f32) -> tok::TextStyle {
    match role {
        Role::Heading(level) => text_style(heading_size(level), BOLD_WEIGHT, UI_FONT_FAMILY, scale),
        _ => body_font(scale),
    }
}
