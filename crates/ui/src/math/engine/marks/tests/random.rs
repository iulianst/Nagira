//! The same for random formulas, which are compared with what the engine draws.

use nagira_markdown::tex::{PartKind, Tex};
use proptest::prelude::*;
use ratex_font::get_math_symbol;
use ratex_types::DisplayItem;

use super::{has_empty_box, is_same_picture, look, open};
use crate::math::engine::tests::build::formulas;
use crate::math::engine::{draw, laid_out, painted};
use crate::math::{Places, Rect};

/// Whether the places of `tex` fit to its parts, if it has some.
fn check(tex: &str, is_display: bool) -> Result<bool, String> {
    let Some(read) = Tex::read(tex) else {
        return Ok(false);
    };
    let (picture, places) = match (open(tex, is_display), draw(tex, is_display, look())) {
        (Ok(open), Ok(plain)) => {
            if !has_empty_box(&read) && !is_same_picture(&open.0, &plain) {
                return Err("the picture is another one".to_owned());
            }
            open
        }
        // A square can be drawn where nothing is an error, but not the other way round.
        (Ok(open), Err(_)) if has_empty_box(&read) => open,
        (Err(_), Err(_)) => return Ok(false),
        (open, plain) => return Err(format!("{:?} but {:?}", open.err(), plain.err())),
    };
    let Some(places) = places else {
        return Ok(false);
    };
    if places.parts.len() != read.parts().len() || places.boxes.len() != read.boxes().len() {
        return Err("a place is lacking".to_owned());
    }
    // In em. What an accent or a `\,` below zero does can be a little beside the picture.
    let (width, height) = (
        picture.size.width,
        picture.size.ascent + picture.size.descent,
    );
    let fits = |place: &Rect| {
        place.left >= -1.0
            && place.right <= width + 1.0
            && place.left <= place.right + 1e-3
            && place.top <= place.bottom + 1e-3
            && place.bottom - place.top <= height + 2.0
    };
    for place in places.parts.iter().flatten().chain(&places.boxes) {
        if !fits(place) {
            return Err(format!("{place:?} is not in {:?}", picture.size));
        }
    }
    for (part, place) in read.parts().iter().zip(&places.parts) {
        let own = &tex[part.range.start as usize..part.range.end as usize];
        let is_seen = part.kind == PartKind::Sign
            && own != r"\colon"
            && own != "~"
            && (own.len() == 1 || get_math_symbol(own).is_some());
        if is_seen && place.is_none() {
            return Err(format!("{own} at {} has no place", part.range.start));
        }
    }
    if !has_empty_box(&read) {
        are_where_they_are_drawn(tex, is_display, &read, &places)?;
    }
    Ok(true)
}

/// Here signs share a mark, and which letter is which of them is not known.
#[test]
fn there_are_no_places_if_one_is_not_sure() {
    for tex in [
        r"\overset{~'}{a}",
        r"\mathbf{\slashed{a}b}",
        r"{\bf \max_x f}",
        r"\mathbf{\underbrace{x}_n}",
    ] {
        let (picture, places) = open(tex, true).expect("it is drawn");
        assert_eq!(places, None, "{tex}");
        let plain = draw(tex, true, look()).expect("it is drawn");
        assert!(is_same_picture(&picture, &plain), "{tex}");
    }
}

/// A bracket can be drawn as a shape, and a `\ne` is two letters. Together they are as many letters as signs.
#[test]
fn letters_are_not_only_counted() {
    for tex in [
        r"\mathbf{x \big|_a^b y \ne_c z}",
        r"{\bf \Bigl|_a b \neq_c}",
        r"\mathbf{\shortmid a\ln_2 b}",
    ] {
        for is_display in [true, false] {
            check(tex, is_display).unwrap_or_else(|why| panic!("{tex}: {why}"));
        }
    }
}

/// Whether each letter has its place where the engine draws one like it.
fn are_where_they_are_drawn(
    tex: &str,
    is_display: bool,
    read: &Tex,
    places: &Places,
) -> Result<(), String> {
    let (list, borrowed) = laid_out(tex, is_display)?;
    let (_, left) = painted(&list, &borrowed, look())?;
    let glyphs = list.items.iter().filter_map(|item| match item {
        DisplayItem::GlyphPath {
            x, y, char_code, ..
        } => Some(((x - left) as f32, (*y - list.height) as f32, *char_code)),
        _ => None,
    });
    let glyphs: Vec<_> = glyphs.collect();
    for (part, place) in read.parts().iter().zip(&places.parts) {
        let own = &tex[part.range.start as usize..part.range.end as usize];
        let (Some(place), &[sign]) = (place, own.as_bytes()) else {
            continue;
        };
        let is_here = |&(x, y, code): &(f32, f32, u32)| {
            code == u32::from(sign)
                && (x - place.left).abs() < 1e-3
                && (place.top - 1e-3..=place.bottom + 1e-3).contains(&y)
        };
        if sign.is_ascii_alphanumeric() && !glyphs.iter().any(is_here) {
            return Err(format!("no {own} is drawn at {place:?}"));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn places_fit_to_the_parts(tex in formulas(2), is_display in any::<bool>()) {
        if let Err(why) = check(&tex, is_display) {
            prop_assert!(false, "{}: {}", tex, why);
        }
    }

    /// Any text, most of which the reader refuses.
    #[test]
    fn no_text_panics(tex in r"([a-c0-9^_{}'\\ %&$#\[\]|()+=]|\\(frac|mathbf|dots|text|left|right|not|bm|pmb|big)|я|\r\n){0,24}") {
        if let Err(why) = check(&tex, true) {
            prop_assert!(false, "{}: {}", tex, why);
        }
    }
}
