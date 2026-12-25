//! Draws the text of SVG images. Rune's image cache leaves it out, since it gives an SVG no fonts. Here it gets those
//! of the system that the image names.

use std::path::PathBuf;
use std::{fs, str};

use rune::text::fonts::system_fonts::installed_family_files;
use rune::{ImageLimits, SvgRasterOptions, svg_rgba_with_options};

/// What stands for `sans-serif`, and for a font that is not installed: the first of these that is.
const SANS_SERIF: &[&str] = &[
    "Arial",
    "Helvetica",
    "DejaVu Sans",
    "Liberation Sans",
    "Noto Sans",
    "Roboto",
];

/// What stands for `serif`.
pub(crate) const SERIF: &[&str] = &[
    "Times New Roman",
    "Times",
    "DejaVu Serif",
    "Liberation Serif",
    "Noto Serif",
];

/// What stands for `monospace`.
const MONOSPACE: &[&str] = &[
    "Courier New",
    "Menlo",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
    "Droid Sans Mono",
];

/// How many names of fonts are read from an image. It can be from anywhere, and each name takes time to look up.
const MAX_FAMILIES: usize = 32;

/// How many bytes the fonts of an image can take. Rune refuses more than twice that.
const MAX_FONT_BYTES: u64 = 32 * 1024 * 1024;

/// How the file of a compressed SVG starts.
const GZIP: &[u8] = &[0x1f, 0x8b];

/// An image as its width, height and pixels.
type Drawn = (u32, u32, Vec<u8>);

/// Draws an SVG that may have text, with two pixels to a point. `None` for any other image, and for one that cannot be
/// drawn.
pub(super) fn draw_with_text(bytes: &[u8], limits: ImageLimits) -> Option<Drawn> {
    // The names in a compressed one are not looked for.
    let svg = if bytes.starts_with(GZIP) {
        ""
    } else {
        str::from_utf8(bytes)
            .ok()
            .filter(|svg| may_have_text(svg))?
    };
    // Inside an attribute, a quote can be written like this.
    let svg = svg.replace("&quot;", "'").replace("&apos;", "'");
    let mut options = SvgRasterOptions::new(0).limits(limits);
    for font in fonts(&svg) {
        options = options.font_bytes(font);
    }
    svg_rgba_with_options(bytes, &options)
        .inspect_err(|err| tracing::debug!("cannot draw the text of an image: {err}"))
        .ok()
}

fn may_have_text(svg: &str) -> bool {
    let start = svg.trim_start_matches('\u{feff}').trim_start();
    start.starts_with('<') && (svg.contains("text") || svg.contains("foreignObject"))
}

/// The files of the fonts that `svg` is drawn with. Rune takes the first one for text that names none of the others.
fn fonts(svg: &str) -> Vec<Vec<u8>> {
    let mut stand_in = None;
    let mut named = Vec::new();
    for list in family_lists(svg) {
        for name in list {
            if let Some(names) = generic(name) {
                stand_in.get_or_insert(names);
                break;
            }
            let files = installed_family_files(name);
            if !files.is_empty() {
                named.extend(files);
                break;
            }
        }
    }
    let mut paths = first_installed(stand_in.unwrap_or(SANS_SERIF));
    for path in named {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let mut room = MAX_FONT_BYTES;
    let mut fonts = Vec::new();
    for path in paths {
        let size = fs::metadata(&path).map_or(u64::MAX, |file| file.len());
        if size <= room
            && let Ok(font) = fs::read(&path)
        {
            room -= size;
            fonts.push(font);
        }
    }
    fonts
}

/// The files of the first of `names` that is installed.
pub(crate) fn first_installed(names: &[&str]) -> Vec<PathBuf> {
    let mut files = names.iter().map(|name| installed_family_files(name));
    files.find(|files| !files.is_empty()).unwrap_or_default()
}

/// The fonts that stand for the kind of font `name`, if it is one.
fn generic(name: &str) -> Option<&'static [&'static str]> {
    match name.to_ascii_lowercase().as_str() {
        "sans-serif" | "system-ui" | "cursive" | "fantasy" => Some(SANS_SERIF),
        "serif" => Some(SERIF),
        "monospace" => Some(MONOSPACE),
        _ => None,
    }
}

/// The names of each `font-family` in `svg`, in an attribute or in CSS.
fn family_lists(svg: &str) -> Vec<Vec<&str>> {
    let mut lists: Vec<Vec<&str>> = Vec::new();
    let mut left = MAX_FAMILIES;
    for rest in svg.split("font-family").skip(1) {
        let list = family_list(rest, left);
        if !list.is_empty() && !lists.contains(&list) {
            left -= list.len();
            lists.push(list);
        }
        if left == 0 {
            break;
        }
    }
    lists
}

/// The names, at most `max`, in what follows a `font-family`.
fn family_list(rest: &str, max: usize) -> Vec<&str> {
    let rest = rest.trim_start();
    let mut rest = match rest.strip_prefix('=') {
        Some(value) => value.trim_start().get(1..).unwrap_or_default(),
        None => rest.strip_prefix(':').unwrap_or_default(),
    };
    let mut names = Vec::new();
    while names.len() < max {
        rest = rest.trim_start();
        let quote = rest
            .chars()
            .next()
            .filter(|first| matches!(first, '"' | '\''));
        let name = if let Some(quote) = quote {
            let Some((name, after)) = rest[1..].split_once(quote) else {
                break;
            };
            rest = after.trim_start();
            name
        } else {
            let end = rest.find([',', ';', '}', '"', '\'', '<', '!']);
            let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
            rest = after;
            name
        };
        let name = name.trim();
        if !name.is_empty() {
            names.push(name);
        }
        match rest.strip_prefix(',') {
            Some(after) => rest = after,
            None => break,
        }
    }
    names
}

#[cfg(test)]
mod tests;
