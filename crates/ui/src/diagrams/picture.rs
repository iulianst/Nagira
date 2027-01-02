//! A diagram as shapes and labels, read from the SVG that the engine writes.
//!
//! The reader knows only the forms that this engine writes. Anything else is refused, so that a change in the engine
//! never shows half a drawing.

use std::f32::consts::FRAC_PI_2;
use std::mem;
use std::ops::Range;

use rune::shape::StrokeStyle;
use rune::text::{measure, measure_lines};
use rune::tok::Family;
use rune::{Align, Color, El, LineCap, Shape, Span, TextStyle, canvas, el, text};

use super::engine::{Failure, MAX_LABELS};
use super::places::Places;
use crate::style::UI_FONT_FAMILY;

/// How much wider than measured a label is, in points, so that rounding never wraps it.
const SLACK: f32 = 2.0;

/// How many lines a round corner is drawn as. The engine makes as many of it in its own drawing.
const CORNER_LINES: usize = 6;

/// How much the sides of a round corner can differ from its radius, since the engine rounds all of them to hundredths.
const CORNER_SLACK: f32 = 0.05;

/// A rectangle with a longer side than this, in points, is drawn as one and not as an area of points. Rune draws an area
/// that reaches past 8,191 pixels as a picture as large as the window, in each frame anew if there are many.
const LONG_SIDE: f32 = 1_000.0;

/// The weight of text that names none.
const REGULAR: f32 = 400.0;

/// A drawing at its own size. It can be sent to another thread.
#[derive(Clone, Debug)]
pub(crate) struct Picture {
    /// Width and height in points.
    pub(crate) size: [f32; 2],
    /// The bytes it stands for in the cache: the length of its SVG, and what `places` take.
    pub(super) bytes: usize,
    pub(super) shape: Shape,
    pub(super) labels: Vec<Label>,
    /// The lines of each text but the title, by their places in `labels`.
    pub(super) texts: Vec<Range<usize>>,
    /// Where the SVG moves all of its shapes and texts to.
    pub(super) origin: [f32; 2],
    /// For a flowchart that can be edited.
    pub(crate) places: Option<Places>,
    /// How many lines of a flowchart are not understood, and so not drawn.
    pub(crate) unknown: usize,
}

/// One line of text.
#[derive(Clone, Debug)]
pub(super) struct Label {
    pub(super) text: String,
    /// The parts in the monospaced font, with their sizes.
    pub(super) code: Vec<(Range<usize>, f32)>,
    /// The top left corner.
    pub(super) at: [f32; 2],
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) font: TextStyle,
    pub(super) color: Color,
}

/// A drawing with more lines of text than this takes long in the frame that shows it for the first time.
const MANY_LABELS: usize = 500;

/// Reads what the engine has written: `Other` when it has anything unknown, `TooLarge` over `MAX_LABELS`.
pub(super) fn read(svg: &str) -> Result<Picture, Failure> {
    let mut reader = Reader {
        rest: svg,
        offset: [0.0; 2],
        shape: Shape::new(),
        labels: Vec::new(),
        texts: Vec::new(),
    };
    let size = reader.start().ok_or(Failure::Other)?;
    while reader.element().ok_or(Failure::Other)? {
        if reader.labels.len() > MAX_LABELS {
            return Err(Failure::TooLarge);
        }
    }
    Ok(Picture {
        size,
        bytes: svg.len(),
        shape: reader.shape,
        labels: reader.labels,
        texts: reader.texts,
        origin: reader.offset,
        places: None,
        unknown: 0,
    })
}

impl Picture {
    /// How the text of these lines looks, by their places in `labels`.
    pub(crate) fn look_of(&self, lines: &Range<usize>) -> Option<TextLook> {
        let lines = self.labels.get(lines.clone())?;
        let size = |label: &Label| match &*label.code {
            [(range, size)] if *range == (0..label.text.len()) => Some(*size),
            _ => None,
        };
        let sizes: Option<Vec<_>> = lines.iter().map(size).collect();
        Some(TextLook {
            color: lines.first()?.color,
            code: sizes.and_then(|sizes| sizes.first().copied()),
        })
    }

    /// Whether a frame that shows it for the first time takes long.
    pub(crate) fn is_very_large(&self) -> bool {
        self.labels.len() > MANY_LABELS
    }

    /// Draws it at `scale`. It is scaled as a whole, since Rune would lay out all labels again for another font size,
    /// which takes too long for each step of the zoom. With `is_sharp` it lays them out at their size on the screen, else
    /// the text is soft in the first frames of each drawing. The `hidden` lines of text are left out, by their places in
    /// `labels`.
    pub(crate) fn el(&self, scale: f32, hidden: &Range<usize>, is_sharp: bool) -> El {
        let labels = self.labels.iter().zip(0..);
        let shown = labels.filter(|(_, number)| !hidden.contains(number));
        let [width, height] = self.size;
        let shapes = canvas(self.shape.clone())
            .absolute(0.0, 0.0)
            .size(width, height);
        let drawing = el()
            .absolute(0.0, 0.0)
            .size(width, height)
            .origin(0.0, 0.0)
            .scale(scale)
            .child(shapes);
        let own_scale = if is_sharp { scale } else { 1.0 };
        let labels = shown.map(|(label, _)| label.el(own_scale));
        let (drawing, above) = if is_sharp {
            (drawing, Some(labels))
        } else {
            (drawing.children(labels), None)
        };
        // Nothing glides when the zoom changes.
        el().size(width * scale, height * scale)
            .instant_changes()
            .child(drawing)
            .children(above.into_iter().flatten())
    }
}

/// How a text of the drawing looks, apart from its font.
pub(crate) struct TextLook {
    pub(crate) color: Color,
    /// The size of the monospaced font, if all of it is code.
    pub(crate) code: Option<f32>,
}

impl Label {
    /// Laid out at `scale`.
    fn el(&self, scale: f32) -> El {
        let [x, y] = self.at.map(|side| side * scale);
        text(self.text.clone())
            .spans(spans(&self.code, scale))
            .font(scaled(self.font, scale))
            .color(self.color)
            .align(Align::Center)
            .absolute(x - SLACK / 2.0, y)
            .w(self.width * scale + SLACK)
    }
}

/// The `font` at `scale`, with the letter spacing of its own size. That of the system font of a Mac depends on the size, so
/// a smaller text would be wider than its share, and wrap.
pub(crate) fn scaled(font: TextStyle, scale: f32) -> TextStyle {
    TextStyle {
        size: font.size * scale,
        line_height: font.line_height * scale,
        ..font
    }
    .optical_size(font.size)
}

/// The `code` of a label, at `scale`.
fn spans(code: &[(Range<usize>, f32)], scale: f32) -> Vec<Span> {
    code.iter()
        .map(|(range, size)| Span::new(range.start, range.end).mono().size(size * scale))
        .collect()
}

/// What is left to read, and what has been read. All that reads gives `None` for what it does not know.
struct Reader<'a> {
    rest: &'a str,
    /// Where what follows is moved to.
    offset: [f32; 2],
    shape: Shape,
    labels: Vec<Label>,
    texts: Vec<Range<usize>>,
}

/// A text or one line of it, with its parts in the monospaced font.
#[derive(Default)]
struct Line {
    text: String,
    code: Vec<(Range<usize>, f32)>,
}

/// What the lines of a text share.
struct Format {
    font: TextStyle,
    color: Color,
    /// How much of a line is before its `x`, from 0 to 1.
    share_before: f32,
}

impl<'a> Reader<'a> {
    /// Reads the start and gives the size.
    fn start(&mut self) -> Option<[f32; 2]> {
        let tag = self.tag().filter(|tag| tag.name == "svg")?;
        Some([tag.number("width")?, tag.number("height")?])
    }

    /// Reads what is next. `false` at the end.
    fn element(&mut self) -> Option<bool> {
        let tag = self.tag()?;
        match tag.name {
            "g" => {
                self.offset = match tag.get("transform") {
                    Some(transform) => translation(transform)?,
                    None => [0.0; 2],
                };
                // Only the title is before it.
                self.texts.clear();
            }
            "path" => self.path(&tag)?,
            "text" => {
                let start = self.labels.len();
                self.text(&tag)?;
                if self.labels.len() > start {
                    self.texts.push(start..self.labels.len());
                }
            }
            "/g" => {}
            "/svg" if self.rest.trim_end().is_empty() => return Some(false),
            _ => return None,
        }
        Some(true)
    }

    fn tag(&mut self) -> Option<Tag<'a>> {
        let rest = self.rest.trim_start().strip_prefix('<')?;
        let (tag, rest) = rest.split_once('>')?;
        self.rest = rest;
        Tag::parse(tag.strip_suffix('/').unwrap_or(tag))
    }

    fn path(&mut self, tag: &Tag) -> Option<()> {
        let (points, is_closed) = points(tag.get("d")?, self.offset)?;
        let is_filled = tag.get("fill")? != "none";
        let is_stroked = tag.get("stroke").is_some();
        if !is_stroked && (!is_filled || tag.get("stroke-dasharray").is_some()) {
            return None;
        }
        let mut shape = mem::take(&mut self.shape);
        if is_filled {
            let color = tag.color("fill", "fill-opacity")?;
            shape = match long_rect(&points) {
                Some((rect, radius)) => shape.rounded_rect(rect, radius, color),
                None => shape.fill(points.clone(), color),
            };
        }
        if is_stroked {
            let (width, style) = (tag.number("stroke-width")?, tag.stroke_style(is_closed)?);
            let color = tag.color("stroke", "stroke-opacity")?;
            shape = if style.is_dashed() {
                shape.stroke_styled(points, is_closed, width, style, color)
            } else {
                shape.stroke_with(points, is_closed, width, style.cap(), color)
            };
        }
        self.shape = shape;
        Some(())
    }

    /// Reads a text, whose lines each have a place of their own when it has no `y`.
    fn text(&mut self, tag: &Tag) -> Option<()> {
        let format = Format::of(tag)?;
        if tag.get("y").is_some() {
            let line = self.line("/text")?;
            return self.push(tag, line, &format);
        }
        loop {
            let tag = self.tag()?;
            match tag.name {
                "tspan" => {
                    let line = self.line("/tspan")?;
                    self.push(&tag, line, &format)?;
                }
                "/text" => return Some(()),
                _ => return None,
            }
        }
    }

    /// Reads text and code up to the tag `end`.
    fn line(&mut self, end: &str) -> Option<Line> {
        let mut line = Line::default();
        loop {
            line.text += &self.content()?;
            let tag = self.tag()?;
            if tag.name == end {
                return Some(line.trimmed());
            }
            if tag.name != "tspan" || tag.family()? != Family::Mono {
                return None;
            }
            let start = line.text.len();
            line.text += &self.content()?;
            line.code
                .push((start..line.text.len(), tag.number("font-size")?));
            self.tag().filter(|tag| tag.name == "/tspan")?;
        }
    }

    /// The text up to the next tag.
    fn content(&mut self) -> Option<String> {
        let (content, rest) = self.rest.split_at(self.rest.find('<')?);
        self.rest = rest;
        Some(unescaped(content))
    }

    /// Adds `line`, whose place `tag` has.
    fn push(&mut self, tag: &Tag, line: Line, format: &Format) -> Option<()> {
        let [x, baseline] = [tag.number("x")?, tag.number("y")?];
        let Line { text, code } = line;
        if text.is_empty() {
            return Some(());
        }
        let font = format.font;
        let (width, height) = measure(&text, &spans(&code, 1.0), font, None);
        let (_, above) = *measure_lines(&text, font, None).first()?;
        self.labels.push(Label {
            at: [
                x + self.offset[0] - width * format.share_before,
                baseline + self.offset[1] - above,
            ],
            text,
            code,
            width,
            height,
            font,
            color: format.color,
        });
        Some(())
    }
}

impl Line {
    /// Without the spaces at its end, which are not seen but would count for its middle.
    fn trimmed(mut self) -> Self {
        let len = self.text.trim_end().len();
        self.text.truncate(len);
        for (range, _) in &mut self.code {
            *range = range.start.min(len)..range.end.min(len);
        }
        self
    }
}

impl Format {
    fn of(tag: &Tag) -> Option<Self> {
        let size = tag.number("font-size")?;
        let weight = tag.number_or("font-weight", REGULAR)?;
        let font = TextStyle::new(size, weight).family(tag.family()?);
        Some(Self {
            font: match tag.get("font-style") {
                None => font,
                Some("italic") => font.italic(),
                Some(_) => return None,
            },
            color: tag.color("fill", "fill-opacity")?,
            share_before: match tag.get("text-anchor") {
                None => 0.0,
                Some("middle") => 0.5,
                Some("end") => 1.0,
                Some(_) => return None,
            },
        })
    }
}

struct Tag<'a> {
    /// With the `/` of a closing tag.
    name: &'a str,
    attributes: Vec<(&'a str, &'a str)>,
}

impl<'a> Tag<'a> {
    /// Reads what is between `<` and `>`.
    fn parse(tag: &'a str) -> Option<Self> {
        let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
        let known = known_attributes(name)?;
        let mut attributes = Vec::new();
        while !rest.is_empty() {
            let (key, value) = rest.split_once("=\"")?;
            let (value, after) = value.split_once('"')?;
            if !known.contains(&key) {
                return None;
            }
            attributes.push((key, value));
            rest = after.trim_start();
        }
        Some(Self { name, attributes })
    }

    fn get(&self, key: &str) -> Option<&'a str> {
        let mut attributes = self.attributes.iter();
        attributes
            .find(|(name, _)| *name == key)
            .map(|(_, value)| *value)
    }

    fn number(&self, key: &str) -> Option<f32> {
        number(self.get(key)?)
    }

    /// The number `key`, or `usual` when it is left out.
    fn number_or(&self, key: &str, usual: f32) -> Option<f32> {
        self.get(key).map_or(Some(usual), number)
    }

    fn color(&self, key: &str, opacity: &str) -> Option<Color> {
        let hex = self.get(key)?.strip_prefix('#')?;
        let rgb = u32::from_str_radix(hex, 16)
            .ok()
            .filter(|_| hex.len() == 6)?;
        Some(Color::srgb(rgb).alpha(self.number_or(opacity, 1.0)?))
    }

    /// The ends of a line and its dashes. One that `is_closed` has no ends, so it can go without them.
    fn stroke_style(&self, is_closed: bool) -> Option<StrokeStyle> {
        let dashes = self.get("stroke-dasharray");
        let cap = match self.get("stroke-linecap") {
            Some("butt") => LineCap::Butt,
            Some("round") => LineCap::Round,
            Some("square") => LineCap::Square,
            None if is_closed && dashes.is_none() => LineCap::Butt,
            _ => return None,
        };
        let style = StrokeStyle::new().with_cap(cap);
        let Some(dashes) = dashes else {
            return Some(style);
        };
        let (on, off) = dashes.split_once(' ')?;
        let style = style.with_dash_array([number(on)?, number(off)?]);
        style.is_dashed().then_some(style)
    }

    fn family(&self) -> Option<Family> {
        let is_mono = self.get("font-family")?.contains("monospace");
        Some(if is_mono {
            Family::Mono
        } else {
            UI_FONT_FAMILY
        })
    }
}

/// The attributes that a tag can have, or `None` for an unknown one.
fn known_attributes(tag: &str) -> Option<&'static [&'static str]> {
    Some(match tag {
        "svg" => &["xmlns", "width", "height", "viewBox"],
        "g" => &["transform"],
        "path" => &[
            "d",
            "fill",
            "fill-opacity",
            "stroke",
            "stroke-opacity",
            "stroke-width",
            "stroke-linecap",
            "stroke-dasharray",
            "stroke-linejoin",
        ],
        "text" => &[
            "x",
            "y",
            "fill",
            "fill-opacity",
            "font-family",
            "font-size",
            "font-weight",
            "font-style",
            "text-anchor",
        ],
        "tspan" => &["x", "y", "font-family", "font-size"],
        "/svg" | "/g" | "/text" | "/tspan" => &[],
        _ => return None,
    })
}

fn number(value: &str) -> Option<f32> {
    value.parse().ok().filter(|number: &f32| number.is_finite())
}

/// The offset in `translate(x y)`.
fn translation(transform: &str) -> Option<[f32; 2]> {
    let both = transform.strip_prefix("translate(")?.strip_suffix(')')?;
    let (x, y) = both.split_once(' ')?;
    Some([number(x)?, number(y)?])
}

/// The points of a path, moved by `offset`, and whether a `Z` closes it. It starts with `Mx y` and goes on with `Lx y`,
/// `Hx`, `Vy` and the round corners of [`quarter`].
fn points(path: &str, offset: [f32; 2]) -> Option<(Vec<[f32; 2]>, bool)> {
    let open = path.strip_suffix('Z');
    let mut rest = open.unwrap_or(path);
    let mut points: Vec<[f32; 2]> = Vec::new();
    while let Some(command) = rest.chars().next() {
        rest = &rest[command.len_utf8()..];
        let end = rest.find(|sign: char| sign.is_ascii_alphabetic());
        let (numbers, next) = rest.split_at(end.unwrap_or(rest.len()));
        rest = next;
        let numbers: Option<Vec<f32>> = numbers.split(' ').map(number).collect();
        match (command, &*numbers?, points.last().copied()) {
            ('M', &[x, y], None)
            | ('L', &[x, y], Some(_))
            | ('H', &[x], Some([_, y]))
            | ('V', &[y], Some([x, _])) => points.push([x, y]),
            ('A', &[width, height, 0.0, 0.0, 1.0, x, y], Some(from)) => {
                points.extend(quarter(from, [x, y], [width, height])?);
            }
            _ => return None,
        }
    }
    for [x, y] in &mut points {
        *x += offset[0];
        *y += offset[1];
    }
    Some((points, open.is_some()))
}

/// The place of the rectangle with these `points` and the radius of its corners, if it has a side over `LONG_SIDE`.
/// `None` for anything else.
fn long_rect(points: &[[f32; 2]]) -> Option<([f32; 4], f32)> {
    let low = |axis: usize| points.iter().map(|at| at[axis]).fold(f32::MAX, f32::min);
    let high = |axis: usize| points.iter().map(|at| at[axis]).fold(f32::MIN, f32::max);
    let ([left, top], [right, bottom]) = ([low(0), low(1)], [high(0), high(1)]);
    let (width, height) = (right - left, bottom - top);
    if width.max(height) <= LONG_SIDE {
        return None;
    }
    let is_corner = |at: &[f32; 2]| {
        let is_side = |own: f32, sides: [f32; 2]| sides.contains(&own);
        is_side(at[0], [left, right]) && is_side(at[1], [top, bottom])
    };
    // A round one starts where its right top corner does.
    let radius = match points.len() {
        4 if points.iter().all(is_corner) => 0.0,
        len if len > 4 * CORNER_LINES => right - points[0][0],
        _ => return None,
    };
    let inner = |own: f32, from: f32, to: f32| own.max(from + radius).min(to - radius);
    let is_on_side = |&[x, y]: &[f32; 2]| {
        let away = (x - inner(x, left, right)).hypot(y - inner(y, top, bottom));
        (away - radius).abs() < CORNER_SLACK
    };
    // Without round corners, all that is inside would count as on a side.
    let is_rect = points.len() == 4 || radius > CORNER_SLACK && points.iter().all(is_on_side);
    is_rect.then_some(([left, top, width, height], radius))
}

/// The points of a quarter of a circle after `from`, clockwise on the screen up to `to`. `None` for another arc.
fn quarter(from: [f32; 2], to: [f32; 2], radii: [f32; 2]) -> Option<[[f32; 2]; CORNER_LINES]> {
    let way = [to[0] - from[0], to[1] - from[1]];
    let is_quarter = (0..2).all(|axis| (way[axis].abs() - radii[axis]).abs() < CORNER_SLACK);
    if !is_quarter {
        return None;
    }
    // At a right top or left bottom corner it starts across, at the others up or down.
    let is_across = (way[0] > 0.0) == (way[1] > 0.0);
    Some(std::array::from_fn(|line| {
        let turn = FRAC_PI_2 * (line + 1) as f32 / CORNER_LINES as f32;
        let (ahead, aside) = (turn.sin(), 1.0 - turn.cos());
        let [x, y] = if is_across {
            [ahead, aside]
        } else {
            [aside, ahead]
        };
        [from[0] + way[0] * x, from[1] + way[1] * y]
    }))
}

fn unescaped(content: &str) -> String {
    content
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
