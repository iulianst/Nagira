//! Draws the formulas of the page in place of their source.

use std::ops::Range;

use nagira_render::{Math, Role, Row, Span, Style};
use rune::{Color, DecorationStyle, El, InlineImage, TextDecoration, TextStyle, el, text, tok};

use crate::math::{Around, Drawn, Key, Look, MARGIN, Shown};
use crate::mode::Mode;
use crate::page::{over, over_block};
use crate::style::{body_font, code_font, font, line_height, selection_fill, text_color};
use crate::view::items::{INDENT, code_card, in_colors, indented};
use crate::view::pictures::Pictures;

/// The size of the text of a formula, for the size of the text around it: that of `KaTeX`.
pub(crate) const EM: f32 = 1.21;

/// How many formulas of one text are drawn. Rune's time for a text grows faster than the square of their number: 300 took
/// 70 ms, and 3,000 12 seconds. The rest show their source.
pub(crate) const MOST_IN_TEXT: usize = 200;

/// The space above and below a formula with a line of its own, in points.
pub(crate) const PAD_Y: f32 = 4.0;

/// The size of a text that is not seen, in points.
const UNSEEN: f32 = 0.0001;

/// The width of a text with room for one letter, for the width of the letter.
const ONE_LETTER: f32 = 1.01;

/// How many pixels a formula gets for a point at the least, as on a screen of a scale of 2. With fewer, thin lines blur.
const FEWEST_PIXELS: f32 = 2.0;

/// How many at the most.
const MOST_PIXELS: f32 = 4.0;

/// How many pixels a formula gets for a point on a screen of this `scale`.
pub(crate) fn pixels(scale: f32) -> f32 {
    scale.ceil().clamp(FEWEST_PIXELS, MOST_PIXELS)
}

/// How formulas are drawn in a text: what that is, its color, that of links and that of the mark on a
/// formula that cannot be drawn.
#[derive(Clone, Copy)]
pub(crate) struct Inks {
    around: Around,
    text: Color,
    link: Color,
    mark: Color,
}

impl Inks {
    pub(crate) fn new(around: Around, t: &tok::Theme, link: Color) -> Self {
        Self {
            around,
            text: text_color(around.is_quoted, t),
            link,
            mark: t.text_secondary,
        }
    }

    /// What to show for a formula, which is asked for.
    pub(crate) fn shown(self, math: &Math, is_link: bool, pictures: Pictures<'_>) -> Shown {
        shown(math, self, is_link, pictures)
    }

    /// The picture of a formula in a line of text, made smaller if it is wider than there is room.
    pub(crate) fn picture(
        self,
        formula: &Drawn,
        math: &Math,
        pictures: Pictures<'_>,
    ) -> InlineImage {
        let em = self.em_of(formula, pictures);
        picture(formula, em, &one_line(&math.tex))
    }

    /// One em of the picture of a formula in a line of text, in points.
    pub(crate) fn em_of(self, formula: &Drawn, pictures: Pictures<'_>) -> f32 {
        let em = em(self.around.size, pictures);
        let share = pictures.width.max(1.0) / (formula.size.width * em);
        em * share.min(1.0)
    }

    /// The color of the mark on a formula that cannot be drawn.
    pub(crate) fn mark(self) -> Color {
        self.mark
    }
}

/// `drawn`, the text of `row`, with its formulas.
pub(crate) fn in_row(
    row: &Row,
    drawn: El,
    t: &tok::Theme,
    link: Color,
    pictures: Pictures<'_>,
) -> El {
    if row.math.is_empty() {
        return drawn;
    }
    let inks = Inks::new(around(row, font(row.role, 1.0).size), t, link);
    let pictures = pictures.within(pictures.width - row.depth as f32 * INDENT);
    in_text(&row.text, &row.math, &row.spans, drawn, inks, pictures)
}

/// `drawn`, which shows `content` with these spans, with those of its formulas that are drawn, and a mark on those that
/// cannot be.
pub(crate) fn in_text(
    content: &str,
    math: &[Math],
    spans: &[Span],
    drawn: El,
    inks: Inks,
    pictures: Pictures<'_>,
) -> El {
    if math.is_empty() {
        return drawn;
    }
    // Both are in order.
    let mut rest = spans.iter().filter(|span| span.style == Style::Link);
    let mut link = rest.next();
    let mut places = Vec::new();
    let drawn = math.iter().take(MOST_IN_TEXT).fold(drawn, |drawn, math| {
        while link.is_some_and(|link| link.range.end <= math.range.start) {
            link = rest.next();
        }
        let is_link = link.is_some_and(|link| link.range.start <= math.range.start);
        let range = math.range.start as usize..math.range.end as usize;
        match shown(math, inks, is_link, pictures) {
            Shown::Drawn(formula) => {
                places.push(range.clone());
                drawn.inline_image(range, inks.picture(&formula, math, pictures))
            }
            Shown::Failed => drawn.text_decoration(mark(range, inks.mark)),
            Shown::NoRoom | Shown::Waiting => drawn,
        }
    });
    pictures.s.formulas.texts.set(pictures.at, content, places);
    drawn
}

/// The text of `row`, which has this `size` before the zoom.
fn around(row: &Row, size: f32) -> Around {
    Around {
        size,
        is_quoted: !row.quotes.is_empty(),
    }
}

/// The formula that is all of `row`, which has a line of its own.
pub(crate) fn alone(row: &Row) -> Option<&Math> {
    let is_alone = matches!(row.role, Role::Formula | Role::CodeBlock);
    row.math.first().filter(|_| is_alone)
}

/// `row`, which is the formula `math` alone: its drawing or, until there is one, its source. Edit mode has an empty room
/// while it is being drawn, since it shows the source only of what gets no drawing. In a build without the feature `math`
/// nothing does. `with_head` puts the line with the language on the card of the source.
pub(crate) fn alone_el(
    row: &Row,
    math: &Math,
    t: &tok::Theme,
    pictures: Pictures<'_>,
    with_head: impl FnOnce(El) -> El,
) -> El {
    // Such a row has no links.
    let inks = Inks::new(around(row, body_font(1.0).size), t, t.text);
    let drawn = match shown(math, inks, false, pictures) {
        Shown::Drawn(formula) => return indented(drawn_el(row, math, &formula, t, pictures), row),
        Shown::Failed => source_el(row, t, pictures, Some(inks.mark), with_head),
        Shown::Waiting if cfg!(feature = "math") && pictures.s.mode == Mode::Edit => el()
            .w_full()
            .h(line_height(body_font(pictures.scale).size) + 2.0 * PAD_Y),
        Shown::NoRoom | Shown::Waiting => source_el(row, t, pictures, None, with_head),
    };
    // Keys come before the first drawing too.
    let middle = (pictures.width - row.depth as f32 * INDENT) / 2.0;
    let over = over_open(row, middle, t, pictures);
    indented(drawn.children(over), row)
}

/// The source of the formula that `row` is, as code if it is written as code, and with a mark if there is a color for it.
fn source_el(
    row: &Row,
    t: &tok::Theme,
    pictures: Pictures<'_>,
    mark_ink: Option<Color>,
    with_head: impl FnOnce(El) -> El,
) -> El {
    let texts = &pictures.s.formulas.texts;
    texts.set(pictures.at, &row.text, Vec::new());
    let is_code = row.role == Role::CodeBlock;
    let font = if is_code { code_font } else { body_font };
    let source = source(row, t, pictures);
    let source = source.w_full().font(font(pictures.scale)).wrap();
    // Only a row of code has a language.
    let source = in_colors(source, &row.text, row.language, t, &pictures.s.colors);
    let source = match mark_ink {
        Some(ink) => source.text_decoration(mark(0..row.text.len(), ink)),
        None => source,
    };
    if is_code {
        with_head(code_card(t).child(source))
    } else {
        el().w_full().child(source)
    }
}

/// The text that `row` has, also when its formula is drawn. If it were another one then, or at another place in the row,
/// Rune would drop a selection over it. In Edit mode a selection takes the row as a whole, so nothing finds the text.
fn source(row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    // Code on its card has the same color in a quote.
    let is_quoted = !row.quotes.is_empty() && row.role != Role::CodeBlock;
    let source = text(row.text.as_str())
        .color(text_color(is_quoted, t))
        .selectable(true)
        .selection_color(selection_fill(t));
    if pictures.s.mode == Mode::Edit {
        source.inert()
    } else {
        source
    }
}

/// The formula that `row` is, centred, or in a place that scrolls sideways if there is no room for it.
///
/// A picture in a text cannot take the place of a line break. So the picture is over the text, of which there is one
/// unseen letter as wide as the picture: a second one does not fit, and then the sign for what is left out stands for
/// all of the text. So the text is selected as a whole, and the selection is seen behind the picture.
fn drawn_el(row: &Row, math: &Math, formula: &Drawn, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let em = em(body_font(1.0).size, pictures);
    let room = pictures.width - row.depth as f32 * INDENT;
    let width = formula.size.width * em;
    let height = (formula.size.ascent + formula.size.descent) * em;
    // Without a width all letters would fit, and without a height a copy would leave the text out.
    let (letter, line) = (width.max(1.0), height.max(1.0));
    let whole = 0..row.text.len();
    let source = source(row, t, pictures)
        .font(TextStyle {
            tracking: letter,
            ..TextStyle::new(UNSEEN, 400.0).lh(line)
        })
        .max_lines(1)
        .size(letter * ONE_LETTER, line)
        .a11y_replace(whole.clone(), math.tex.as_str());
    let texts = &pictures.s.formulas.texts;
    texts.set(pictures.at, &row.text, vec![whole]);
    let margin = MARGIN * em;
    let left = ((room - width) / 2.0).max(0.0);
    let picture = el()
        .absolute(left - margin, PAD_Y - margin)
        .size(width + 2.0 * margin, height + 2.0 * margin)
        .pixels(formula.image.pixels())
        .a11y_hidden();
    let place = el().w_full().py(PAD_Y);
    // As `code_card` has it. Else a copy with formats has the code as a paragraph, without its indents.
    let place = match row.role {
        Role::CodeBlock => place.role("code"),
        _ => place,
    };
    let place = if width > room {
        place.scroll_x()
    } else {
        place.justify_center()
    };
    let over = over_open(row, left, t, pictures);
    place.child(source).child(picture).children(over)
}

/// The field for the caret in the drawing of `row`, which begins at `left`, if it is open in Edit mode.
fn over_open(row: &Row, left: f32, t: &tok::Theme, pictures: Pictures<'_>) -> Option<El> {
    let page = pictures.s.page.as_ref()?;
    if !page.is_open_at(row.source) {
        return None;
    }
    let em = em(body_font(1.0).size, pictures);
    let over = over(pictures.s, em, t)?;
    Some(over_block(over, [left, PAD_Y]))
}

/// What to show for a formula in a text with these `inks`.
fn shown(math: &Math, inks: Inks, is_link: bool, pictures: Pictures<'_>) -> Shown {
    let ink = if is_link { inks.link } else { inks.text };
    let look = Look::new(em(inks.around.size, pictures) * pictures.pixels, ink);
    let key = Key::new(&math.tex, math.is_display, inks.around, is_link);
    pictures.s.formulas.get(&key, look)
}

/// One em of a formula, in points, in a text of this `size` before the zoom.
fn em(size: f32, pictures: Pictures<'_>) -> f32 {
    size * EM * pictures.scale
}

fn picture(formula: &Drawn, em: f32, tex: &str) -> InlineImage {
    let [width, ascent, descent] = [
        formula.size.width,
        formula.size.ascent,
        formula.size.descent,
    ]
    .map(|length| length * em);
    InlineImage::new(formula.image.pixels().clone(), width, ascent, descent)
        .bleed(MARGIN * em)
        .label(tex)
}

/// The TeX of a formula in a field, as it shows and as assistive tools read it.
pub(crate) fn one_line(tex: &str) -> String {
    tex.trim().replace(['\r', '\n'], " ")
}

/// The dotted line under a formula that cannot be drawn.
pub(crate) fn mark(range: Range<usize>, ink: Color) -> TextDecoration {
    TextDecoration::underline(range)
        .style(DecorationStyle::Dotted)
        .color(ink)
}
