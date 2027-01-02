//! Letters that the `KaTeX` fonts lack, such as `ș`, `€` and those of Cyrillic and Chinese, from the fonts of the system.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use ratex_layout::FallbackGlyphMetrics;
use ratex_types::{DisplayItem, DisplayList};
use rune::text::fonts::blob::FontBlob;
use rune::text::fonts::system_fonts::blobs::load_blob;
use rune::text::fonts::system_fonts::dispatch::script_fallback_paths;
use rune_font::{FontRef, face_count, tags};

use super::svg::{Outline, is_space, katex_letter, letter_in};
use crate::images::svg::{SERIF, first_installed};

/// What is not zero in the style of a bold or italic font, as its `head` table has it.
const BOLD_OR_ITALIC: u16 = 0b11;

/// The weight of a font that is neither light nor bold.
const REGULAR: u16 = 400;

/// A letter whose font also has the signs that go with Chinese and Japanese, such as `（` and `、`.
const CHINESE: char = '日';

/// Fonts of Apple with Chinese and Japanese whose outlines can be read. Those of `PingFang`, which the system takes
/// first, are in a form that only the system draws.
const READABLE_CHINESE: &[&str] = &["Hiragino Sans GB", "Hiragino Sans", "Heiti SC", "Heiti TC"];

/// The space of Chinese and Japanese, which is as wide as their letters.
pub(super) const WIDE_SPACE: char = '\u{3000}';

/// The letters that a formula has from the fonts of the system. They are upright and not bold, as the engine does not
/// say what they should be.
#[derive(Default)]
pub(super) struct Borrowed(HashMap<u32, Outline>);

impl Borrowed {
    /// Finds the letters of `list` that the `KaTeX` fonts lack. A letter that no font has is an error.
    pub(super) fn find(list: &DisplayList) -> Result<Self, String> {
        let mut found = HashMap::new();
        let mut seen = HashSet::new();
        let mut fonts = Fonts::default();
        for item in &list.items {
            let DisplayItem::GlyphPath {
                font, char_code, ..
            } = item
            else {
                continue;
            };
            let is_known = *char_code < 0x80 || is_space(*char_code);
            if is_known || !seen.insert((font, *char_code)) {
                continue;
            }
            if found.contains_key(char_code) || katex_letter(font, *char_code)?.is_some() {
                continue;
            }
            let outline = char::from_u32(*char_code)
                .filter(|letter| stands_alone(*letter))
                .and_then(|letter| fonts.letter(letter))
                .ok_or_else(|| format!("no font has U+{char_code:04X}"))?;
            found.insert(*char_code, outline);
        }
        Ok(Self(found))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn get(&self, char_code: u32) -> Option<&Outline> {
        self.0.get(&char_code)
    }

    /// How much room each letter takes, in em. The engine does not know how wide the space of Chinese and Japanese is.
    pub(super) fn sizes(&self) -> Arc<HashMap<char, FallbackGlyphMetrics>> {
        let sizes = self.0.iter().filter_map(|(char_code, outline)| {
            let (bottom, top) = outline.bounds.y;
            let em = outline.units_per_em;
            let size = FallbackGlyphMetrics {
                width: outline.advance / em,
                height: top.max(0.0) / em,
                depth: (-bottom).max(0.0) / em,
            };
            Some((char::from_u32(*char_code)?, size))
        });
        let space = FallbackGlyphMetrics {
            width: 1.0,
            height: 0.0,
            depth: 0.0,
        };
        Arc::new(sizes.chain([(WIDE_SPACE, space)]).collect())
    }
}

/// Whether a letter looks the same in every word. Those of Arabic join, Hebrew goes from right to left, and the signs of
/// other scripts stand above or below each other, which one letter after the other gets wrong.
fn stands_alone(letter: char) -> bool {
    let is_mark = matches!(letter,
        '\u{300}'..='\u{36F}' | '\u{483}'..='\u{489}' | '\u{20D0}'..='\u{20FF}'
        | '\u{302A}'..='\u{302F}' | '\u{3099}'..='\u{309A}');
    let is_alone = matches!(letter,
        // Latin, Greek, Cyrillic and Armenian, then Georgian.
        '\u{A1}'..='\u{58F}' | '\u{10A0}'..='\u{10FF}'
        // More of Latin and Greek, then punctuation and signs.
        | '\u{1E00}'..='\u{1FFF}' | '\u{2010}'..='\u{2BFF}'
        // Chinese, Japanese and Korean.
        | '\u{2E80}'..='\u{A4CF}' | '\u{AC00}'..='\u{D7A3}' | '\u{F900}'..='\u{FAFF}'
        | '\u{FF01}'..='\u{FFEE}' | '\u{20000}'..='\u{3FFFF}'
        // Mathematical letters.
        | '\u{1D400}'..='\u{1D7FF}');
    // These are not to be seen, but fonts draw them, some as a box: a soft hyphen, what turns the direction of the text,
    // and the signs of a product or a function that nobody writes.
    let is_hidden = matches!(letter, '\u{AD}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}');
    is_alone && !is_mark && !is_hidden
}

/// The files of fonts that a formula has needed so far. Rune maps them into memory and keeps the last ones.
#[derive(Default)]
struct Fonts {
    files: Vec<Vec<FontBlob>>,
}

impl Fonts {
    /// The outline of a letter. The first fonts look like those of a formula, then comes the one that the system takes.
    /// Linux and Android choose that by the script, which a sign such as `（` has none of.
    fn letter(&mut self, letter: char) -> Option<Outline> {
        if self.files.is_empty() {
            self.add(&first_installed(SERIF));
        }
        let known = self.files.iter().find_map(|files| letter_of(files, letter));
        known
            .or_else(|| self.letter_like(letter, letter))
            .or_else(|| self.letter_like(CHINESE, letter))
    }

    /// The outline of a letter from the font that the system takes for `other`.
    fn letter_like(&mut self, other: char, letter: char) -> Option<Outline> {
        self.add(&script_fallback_paths(0, other, None));
        let found = letter_of(self.files.last()?, letter);
        if found.is_some() || !cfg!(target_vendor = "apple") {
            return found;
        }
        // Heiti can be another name of PingFang, so one that is installed is not enough.
        READABLE_CHINESE.iter().find_map(|name| {
            self.add(&first_installed(&[name]));
            letter_of(self.files.last()?, letter)
        })
    }

    fn add(&mut self, paths: &[PathBuf]) {
        let files = paths.iter().filter_map(|path| load_blob(path));
        self.files.push(files.collect());
    }
}

/// The outline of a letter from the most regular one of these fonts that has it.
fn letter_of(files: &[FontBlob], letter: char) -> Option<Outline> {
    let faces = files.iter().flat_map(|file| {
        let count = face_count(file.data()).unwrap_or(0);
        (0..count).filter_map(|index| FontRef::from_index(file.data(), index).ok())
    });
    let mut faces: Vec<_> = faces.collect();
    faces.sort_by_key(|face| {
        let style = face.head().map_or(0, |head| head.mac_style);
        let weight = if has_weights(face) {
            REGULAR
        } else {
            face.os2().map_or(REGULAR, |os2| os2.weight_class)
        };
        (style & BOLD_OR_ITALIC, weight.abs_diff(REGULAR))
    });
    faces.iter().find_map(|face| {
        // One font can have all weights, and Noto Sans CJK is thin then unless it is asked for another one.
        let mut style = Vec::new();
        face.normalize_coords(&[(tags::WGHT, f32::from(REGULAR))], &mut style)
            .ok()?;
        let outline = letter_in(face, letter.into(), &style).ok().flatten()?;
        // A font of colored signs has some without an outline.
        (!outline.path.is_empty()).then_some(outline)
    })
}

/// Whether a font can be drawn in more than one weight.
fn has_weights(face: &FontRef<'_>) -> bool {
    let axes = face.fvar().ok().flatten();
    axes.is_some_and(|axes| axes.axes().any(|axis| axis.tag == tags::WGHT))
}

#[cfg(test)]
pub(super) mod tests;
