//! Writes a formula that is laid out as an SVG, in em and with y down.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt::{self, Write};

use ratex_font::font_and_metric_for_mathematical_alphanumeric;
use ratex_types::{Color, DisplayItem, DisplayList, PathCommand};
use rune_font::{F2Dot14, FontError, FontRef, GlyphId, GlyphScratch, OutlineSink};

use super::borrowed::Borrowed;
use super::{MARGIN, MAX_EM, TOO_LARGE};

/// How long the SVG can get, in bytes. Rune takes several times that to draw it.
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// How many times the letters, lines and shapes of a formula can cover its picture. Rune paints all of them, also those
/// that are under others. A large picture takes 5 ms each time in a release build.
const MAX_COATS: f64 = 100.0;

/// How wide the lines of a shape that is not filled are, in em.
const STROKE: f64 = 0.04;

/// How long a dash and the space after it are, in em.
const DASHES: &str = "0.18 0.12";

/// The outline of a letter, y up.
pub(super) struct Outline {
    /// As the `d` of a `path`.
    pub(super) path: String,
    pub(super) bounds: Bounds,
    /// How far from its start the next letter is.
    pub(super) advance: f64,
    pub(super) units_per_em: f64,
}

/// Where something starts and ends, from left to right and in height. What is empty ends before it starts.
pub(super) struct Bounds {
    pub(super) x: (f64, f64),
    pub(super) y: (f64, f64),
}

/// The outlines of a formula: those that it has needed so far, by font and character, and those that are not of the
/// `KaTeX` fonts.
struct Outlines<'a> {
    own: HashMap<(&'a str, u32), Outline>,
    borrowed: &'a Borrowed,
}

impl<'a> Outlines<'a> {
    fn find(&mut self, font: &'a str, char_code: u32) -> Result<&Outline, String> {
        Ok(match self.own.entry((font, char_code)) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => match katex_letter(font, char_code)? {
                Some(outline) => entry.insert(outline),
                None => self
                    .borrowed
                    .get(char_code)
                    .ok_or_else(|| format!("no font has U+{char_code:04X}"))?,
            },
        })
    }

    /// The outline of a letter that was needed before. A space has none.
    fn get(&self, font: &'a str, char_code: u32) -> Option<&Outline> {
        let own = self.own.get(&(font, char_code));
        own.or_else(|| self.borrowed.get(char_code))
    }
}

/// The formula as an SVG, and where it starts and ends from left to right, without the margin. What has no color of its
/// own gets that of the ink.
pub(super) fn write(
    list: &DisplayList,
    ink: [u8; 3],
    borrowed: &Borrowed,
) -> Result<(String, (f64, f64)), String> {
    let margin = f64::from(MARGIN);
    let mut svg = Limited(String::new());
    let mut outlines = Outlines {
        own: HashMap::new(),
        borrowed,
    };
    let (left, right) = reach(list, &mut outlines)?;
    let width = right - left;
    // This does not hold for what is not a number either.
    if !(0.0..=MAX_EM).contains(&width) {
        return Err(TOO_LARGE.to_owned());
    }
    let height = list.total_height() + 2.0 * margin;
    let coats = coats(list, &outlines, width + 2.0 * margin, height);
    if !(0.0..=MAX_COATS).contains(&coats) {
        return Err("the formula has too much to paint".to_owned());
    }
    write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}">"#,
        left - margin,
        -margin,
        width + 2.0 * margin,
        height
    )
    .map_err(too_long)?;
    for item in &list.items {
        write_item(&mut svg, item, ink, &mut outlines)?;
    }
    svg.write_str("</svg>").map_err(too_long)?;
    Ok((svg.0, (left, right)))
}

/// How many times the letters, lines and shapes cover a picture of this size, each taken for a rectangle. `outlines` has
/// those of all letters.
fn coats<'a>(list: &'a DisplayList, outlines: &Outlines<'a>, width: f64, height: f64) -> f64 {
    let areas = list.items.iter().map(|item| {
        let (across, down) = match item {
            DisplayItem::GlyphPath {
                scale,
                font,
                char_code,
                ..
            } => {
                let Some(outline) = outlines.get(font, *char_code) else {
                    return 0.0;
                };
                let scale = scale / outline.units_per_em;
                let Bounds { x, y } = &outline.bounds;
                ((x.1 - x.0) * scale, (y.1 - y.0) * scale)
            }
            DisplayItem::Rect { width, height, .. } => (*width, *height),
            DisplayItem::Line {
                width, thickness, ..
            } => (*width, *thickness),
            DisplayItem::Path { commands, .. } => {
                let Bounds { x, y } = bounds(commands);
                (x.1 - x.0, y.1 - y.0)
            }
        };
        // A `\rule` can have a size below zero, which must not make room for others.
        across.clamp(0.0, width) * down.clamp(0.0, height)
    });
    areas.sum::<f64>() / (width * height)
}

/// Where the formula starts and ends from left to right. The engine leaves out what stands out beside it, as the limits
/// of a sum in `\mathclap` do. Here that counts, unless the margin has room for it.
fn reach<'a>(list: &'a DisplayList, outlines: &mut Outlines<'a>) -> Result<(f64, f64), String> {
    let (mut left, mut right) = (0.0_f64, list.width);
    for item in &list.items {
        let (start, end) = match item {
            DisplayItem::GlyphPath {
                x,
                scale,
                font,
                char_code,
                ..
            } => {
                if is_space(*char_code) {
                    continue;
                }
                let outline = outlines.find(font, *char_code)?;
                let scale = scale / outline.units_per_em;
                let (start, end) = outline.bounds.x;
                (x + start * scale, x + end * scale)
            }
            DisplayItem::Line { x, width, .. } | DisplayItem::Rect { x, width, .. } => {
                (*x, x + width)
            }
            DisplayItem::Path { x, commands, .. } => {
                let (start, end) = bounds(commands).x;
                (x + start, x + end)
            }
        };
        left = left.min(start);
        right = right.max(end);
    }
    let margin = f64::from(MARGIN);
    Ok((
        if left < -margin { left } else { 0.0 },
        if right > list.width + margin {
            right
        } else {
            list.width
        },
    ))
}

/// The bounds of a path, with the points that only bend it.
pub(super) fn bounds(commands: &[PathCommand]) -> Bounds {
    let empty = (f64::INFINITY, f64::NEG_INFINITY);
    let mut bounds = Bounds { x: empty, y: empty };
    for command in commands {
        let points = match command {
            PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => [(*x, *y); 3],
            PathCommand::QuadTo { x1, y1, x, y } => [(*x1, *y1), (*x, *y), (*x, *y)],
            PathCommand::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => [(*x1, *y1), (*x2, *y2), (*x, *y)],
            PathCommand::Close => continue,
        };
        for (x, y) in points {
            bounds.x = (bounds.x.0.min(x), bounds.x.1.max(x));
            bounds.y = (bounds.y.0.min(y), bounds.y.1.max(y));
        }
    }
    bounds
}

/// Some fonts have no letter for a space.
pub(super) fn is_space(char_code: u32) -> bool {
    char::from_u32(char_code).is_some_and(char::is_whitespace)
}

fn write_item<'a>(
    svg: &mut Limited,
    item: &'a DisplayItem,
    ink: [u8; 3],
    outlines: &mut Outlines<'a>,
) -> Result<(), String> {
    match item {
        DisplayItem::GlyphPath {
            x,
            y,
            scale,
            font,
            char_code,
            color,
        } => {
            if is_space(*char_code) {
                return Ok(());
            }
            let outline = outlines.find(font, *char_code)?;
            write_letter(svg, outline, [*x, *y, *scale], &paint("fill", *color, ink))
        }
        DisplayItem::Line {
            x,
            y,
            width,
            thickness,
            color,
            dashed,
        } => {
            let paint = |attribute: &str| paint(attribute, *color, ink);
            write_line(svg, [*x, *y, *width, *thickness], *dashed, paint)
        }
        DisplayItem::Rect {
            x,
            y,
            width,
            height,
            color,
        } => write_rect(svg, [*x, *y, *width, *height], &paint("fill", *color, ink)),
        DisplayItem::Path {
            x,
            y,
            commands,
            fill,
            color,
        } => {
            let paint = |attribute: &str| paint(attribute, *color, ink);
            write_shape(svg, [*x, *y], commands, *fill, paint)
        }
    }
    .map_err(too_long)
}

fn write_letter(
    svg: &mut Limited,
    outline: &Outline,
    [x, y, scale]: [f64; 3],
    fill: &str,
) -> fmt::Result {
    let scale = scale / outline.units_per_em;
    let path = &outline.path;
    write!(
        svg,
        r#"<path transform="matrix({scale} 0 0 {} {x} {y})" d="{path}" {fill}/>"#,
        -scale
    )
}

/// Writes a line from left to right, with `y` at the middle of its thickness.
fn write_line(
    svg: &mut Limited,
    [x, y, width, thickness]: [f64; 4],
    is_dashed: bool,
    paint: impl Fn(&str) -> String,
) -> fmt::Result {
    if !is_dashed {
        let top = y - thickness / 2.0;
        return write_rect(svg, [x, top, width, thickness], &paint("fill"));
    }
    let stroke = paint("stroke");
    write!(
        svg,
        r#"<path d="M{x} {y}h{width}" stroke-width="{thickness}" stroke-dasharray="{DASHES}" {stroke}/>"#
    )
}

fn write_rect(svg: &mut Limited, [x, y, width, height]: [f64; 4], fill: &str) -> fmt::Result {
    write!(
        svg,
        r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" {fill}/>"#
    )
}

/// Writes a brace, an arrow, a tall bracket or the like.
fn write_shape(
    svg: &mut Limited,
    [x, y]: [f64; 2],
    commands: &[PathCommand],
    is_filled: bool,
    paint: impl Fn(&str) -> String,
) -> fmt::Result {
    write!(svg, r#"<path transform="translate({x} {y})" d=""#)?;
    write_path(svg, commands)?;
    if is_filled {
        write!(svg, r#"" {}/>"#, paint("fill"))
    } else {
        write!(
            svg,
            r#"" fill="none" stroke-width="{STROKE}" {}/>"#,
            paint("stroke")
        )
    }
}

fn write_path(path: &mut impl Write, commands: &[PathCommand]) -> fmt::Result {
    for command in commands {
        match command {
            PathCommand::MoveTo { x, y } => write!(path, "M{x} {y}"),
            PathCommand::LineTo { x, y } => write!(path, "L{x} {y}"),
            PathCommand::QuadTo { x1, y1, x, y } => write!(path, "Q{x1} {y1} {x} {y}"),
            PathCommand::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => write!(path, "C{x1} {y1} {x2} {y2} {x} {y}"),
            PathCommand::Close => path.write_char('Z'),
        }?;
    }
    Ok(())
}

/// The attribute `fill` or `stroke` with `color`. Black, which is also what has no color of its own, becomes the ink,
/// however much can be seen through it: it could not be seen on a dark page.
fn paint(attribute: &str, color: Color, ink: [u8; 3]) -> String {
    let [red, green, blue] = if [color.r, color.g, color.b] == [0.0; 3] {
        ink
    } else {
        [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8)
    };
    let alpha = color.a;
    format!(r##"{attribute}="#{red:02x}{green:02x}{blue:02x}" {attribute}-opacity="{alpha}""##)
}

/// Reads a letter from the `KaTeX` fonts, if they have it. The engine names a font for each, also for those that no font
/// has.
pub(super) fn katex_letter(font: &str, char_code: u32) -> Result<Option<Outline>, String> {
    // The mathematical letters of Unicode, such as a bold `𝐱`, are where the plain ones are, in whatever font the engine
    // takes for them.
    let letter = font_and_metric_for_mathematical_alphanumeric(char_code)
        .map_or(char_code, |(_, letter)| letter);
    let Some(file) = ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{font}.ttf")) else {
        return Ok(None);
    };
    FontRef::from_data(&file)
        .and_then(|font| letter_in(&font, letter, &[]))
        .map_err(|err| err.to_string())
}

/// Reads a letter from a font, if the font has it. `style` is the one to take of a font that can be varied.
pub(super) fn letter_in(
    font: &FontRef<'_>,
    char_code: u32,
    style: &[F2Dot14],
) -> Result<Option<Outline>, FontError> {
    let glyph = font.cmap()?.map_codepoint(char_code);
    let Some(glyph) = glyph.filter(|glyph| *glyph != GlyphId::NOTDEF) else {
        return Ok(None);
    };
    let mut pen = Pen::default();
    font.outline_glyph(glyph, style, &mut GlyphScratch::new(), &mut pen)?;
    let mut path = String::new();
    // A `String` takes whatever is written to it.
    let _ = write_path(&mut path, &pen.0);
    Ok(Some(Outline {
        path,
        bounds: bounds(&pen.0),
        advance: f64::from(font.advance_width(glyph, None, style).unwrap_or_default()),
        units_per_em: f64::from(font.head()?.units_per_em),
    }))
}

/// Takes the outline of a letter.
#[derive(Default)]
struct Pen(Vec<PathCommand>);

impl OutlineSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let [x, y] = [x, y].map(f64::from);
        self.0.push(PathCommand::MoveTo { x, y });
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let [x, y] = [x, y].map(f64::from);
        self.0.push(PathCommand::LineTo { x, y });
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let [x1, y1, x, y] = [x1, y1, x, y].map(f64::from);
        self.0.push(PathCommand::QuadTo { x1, y1, x, y });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let [x1, y1, x2, y2, x, y] = [x1, y1, x2, y2, x, y].map(f64::from);
        self.0.push(PathCommand::CubicTo {
            x1,
            y1,
            x2,
            y2,
            x,
            y,
        });
    }

    fn close(&mut self) {
        self.0.push(PathCommand::Close);
    }
}

/// A text that takes no more than `MAX_BYTES`.
struct Limited(String);

impl Write for Limited {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        if self.0.len() + part.len() > MAX_BYTES {
            return Err(fmt::Error);
        }
        self.0.push_str(part);
        Ok(())
    }
}

/// `Limited` is the only one that refuses to be written to.
fn too_long(_: fmt::Error) -> String {
    "the picture takes too much memory".to_owned()
}
