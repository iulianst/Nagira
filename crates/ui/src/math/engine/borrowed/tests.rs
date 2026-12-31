use super::super::tests::{drawn, drawn_in, refused};
use super::*;

/// Whether the system has one of the first fonts. The tests that need them do nothing without.
fn has_serif() -> bool {
    !first_installed(SERIF).is_empty()
}

/// Whether the letters of `tex` can be drawn on this machine. Those of Chinese and Japanese can lack a font, but only on Linux:
/// the other systems come with one.
pub(crate) fn has_letters(tex: &str) -> bool {
    if !tex.contains([CHINESE, '本']) {
        return true;
    }
    let is_there = Fonts::default().letter(CHINESE).is_some();
    assert!(
        is_there || cfg!(target_os = "linux"),
        "no font has {CHINESE}"
    );
    is_there
}

fn width(tex: &str) -> f32 {
    drawn(tex).size.width
}

#[test]
fn letters_of_other_fonts_are_drawn() {
    if !has_serif() {
        return;
    }
    for tex in [
        r"\text{și}",
        r"\text{preț} = 5\,€",
        r"\text{Łódź «x» ¿y?}",
        r"\text{если } x > 0",
        "цена",
        r"\frac{\text{вес}}{\sqrt{ș}}",
        r"\ce{ș}",
    ] {
        drawn(tex);
        drawn_in(tex, false).unwrap_or_else(|why| panic!("{tex}: {why}"));
    }
}

#[test]
fn each_letter_gets_the_room_that_it_takes() {
    if !has_serif() {
        return;
    }
    // Without the size from its own font, each letter would take half of an em.
    let (narrow, wide) = (width(r"\text{і}"), width(r"\text{ш}"));
    assert!(wide > 1.5 * narrow, "{narrow} {wide}");
    let both = width(r"\text{іш}");
    assert!((both - narrow - wide).abs() < 0.01, "{both}");
    // The comma is below the line.
    assert!(drawn(r"\text{ș}").size.descent > drawn(r"\text{s}").size.descent + 0.1);
}

/// The space of Japanese and Chinese text, `\u{3000}`, is as wide as their letters.
#[test]
fn a_wide_space_is_one_em_wide() {
    for (with, without) in [
        ("a\u{3000}b", "ab"),
        ("\\text{a\u{3000}b}", r"\text{ab}"),
        ("\\operatorname{a\u{3000}b}", r"\operatorname{ab}"),
        ("\\verb|a\u{3000}b|", r"\verb|ab|"),
        ("\\text{日\u{3000}本}", r"\text{日本}"),
    ] {
        if !has_letters(with) {
            continue;
        }
        let room = width(with) - width(without);
        assert!((room - 1.0).abs() < 0.01, "{with}: {room}");
    }
}

#[test]
fn letters_get_their_room_in_operators_and_as_code_too() {
    if !has_serif() {
        return;
    }
    let plain = width(r"\text{шші}");
    for tex in [
        r"\operatorname{шші}",
        r"\operatorname*{шші}",
        r"\verb|шші|",
        r"\url{шші}",
    ] {
        assert!((width(tex) - plain).abs() < 0.01, "{tex}");
    }
    // The other letters stay as they are.
    let both = width(r"\verb*|a b|") + width(r"\text{ш}");
    assert!((width(r"\verb*|aш b|") - both).abs() < 0.01);
    let both = width(r"\operatorname{ab}") + width(r"\text{ш}");
    assert!((width(r"\operatorname{aшb}") - both).abs() < 0.01);
}

#[test]
fn a_letter_is_not_drawn_without_its_mark() {
    // A `й`, a `ή` and an arrow that is struck out, each written as two signs.
    for letter in ["и\u{306}", "η\u{301}", "→\u{338}"] {
        for tex in [
            letter.to_owned(),
            format!(r"\text{{{letter}}}"),
            format!(r"\operatorname{{{letter}}}"),
        ] {
            assert!(refused(&tex).contains("mark"), "{tex}");
        }
    }
    drawn("\\text{e\u{301}}");
}

#[test]
fn greek_letters_are_upright_in_operators() {
    if !has_serif() {
        return;
    }
    // The sine and the tangent in Greek, and letters that look like Latin ones.
    for name in ["ημ", "εφ", "ΑΒ"] {
        let operator = drawn(&format!(r"\operatorname{{{name}}}"));
        let text = drawn(&format!(r"\text{{{name}}}"));
        assert!(operator.rgba == text.rgba, "{name}");
    }
}

#[test]
fn signs_beside_letters_of_other_fonts_are_drawn() {
    if !has_serif() {
        return;
    }
    // These signs are commands, and the engine would draw a backslash for each.
    for sign in [r"\_", r"\%", r"\Gamma"] {
        let operator = drawn(&format!(r"\operatorname{{ш{sign}}}"));
        assert!(operator.rgba == drawn(&format!("ш{sign}")).rgba, "{sign}");
    }
    for accent in ['˚', '¨', 'ˇ'] {
        let both = width(&format!(r"\text{{{accent}С}}"));
        let letter = width(r"\text{С}");
        assert!(both > letter + 0.2, "{accent}: {letter} {both}");
        drawn(&format!(r"\text{{{accent}}}"));
    }
}

#[test]
fn chinese_and_japanese_are_drawn_if_the_system_has_them() {
    for letter in ['日', 'あ', '한'] {
        let tex = format!(r"\text{{{letter}}}");
        if script_fallback_paths(0, letter, None).is_empty() {
            continue;
        }
        let Ok(bitmap) = drawn_in(&tex, true) else {
            continue;
        };
        assert!(bitmap.size.width > 0.7, "{letter}: {}", bitmap.size.width);
    }
}

#[test]
fn letters_that_join_or_stack_are_refused() {
    for tex in [
        r"\text{سلام}",
        r"\text{שלום}",
        r"\text{नमस्ते}",
        r"\text{ไทย}",
        "\\text{x\u{483}}",
        "\\text{\u{E000}}",
        "\\text{co\u{AD}op}",
        "\\text{a\u{202D}b}",
        "f\u{2061}(x)",
        "\\text{\u{378}}",
    ] {
        assert!(refused(tex).contains("U+"), "{tex}");
    }
}

#[test]
fn the_most_regular_font_is_taken() {
    let Some(files) = Some(first_installed(&["Times New Roman"])).filter(|files| files.len() > 1)
    else {
        return;
    };
    let mut files: Vec<_> = files.iter().filter_map(|path| load_blob(path)).collect();
    let first = letter_of(&files, 'ж').expect("a letter").path;
    files.reverse();
    assert_eq!(letter_of(&files, 'ж').expect("a letter").path, first);
}

#[test]
fn a_font_with_all_weights_is_not_thin() {
    for name in ["Noto Sans JP", "Noto Sans CJK JP", "Noto Sans SC"] {
        let files = first_installed(&[name]);
        let files: Vec<_> = files.iter().filter_map(|path| load_blob(path)).collect();
        let Some(face) = files
            .first()
            .and_then(|file| FontRef::from_index(file.data(), 0).ok())
            .filter(has_weights)
        else {
            continue;
        };
        // The weight that the font has when it is not asked for one.
        let is_thin = face.os2().is_ok_and(|os2| os2.weight_class < REGULAR);
        let plain = letter_in(&face, '日'.into(), &[]);
        let plain = plain.expect("a font").expect("a letter").path;
        let taken = letter_of(&files[..1], '日').expect("a letter").path;
        assert_eq!(taken != plain, is_thin, "{name}");
    }
}

#[test]
fn signs_come_from_the_font_of_the_letters_beside_them() {
    if !has_letters(r"\text{（日）}") {
        return;
    }
    for sign in ['（', '、', '「'] {
        let found = Fonts::default().letter_like(CHINESE, sign);
        assert!(found.is_some(), "{sign}");
    }
    // Also when the sign comes first.
    drawn(r"\text{（日）}");
}
