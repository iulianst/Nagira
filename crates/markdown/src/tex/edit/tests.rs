use super::{Deletion, TexEdited, begin_name, delete, delete_part, type_sign};
use crate::tex::BoxName::{
    All, Brackets, Denominator, Group, Index, Letters, Numerator, Power, Root, RootIndex, Text,
};
use crate::tex::{BoxName, PartKind, Place, Tex};

#[derive(Clone, Copy, Debug)]
enum Key {
    Type(char),
    Backspace,
    Delete,
}

use Key::{Backspace, Delete, Type};

/// The TeX without its `¦`, and the last place there in a box with this name.
#[track_caller]
pub(super) fn at_caret(marked: &str, within: BoxName) -> (String, Tex, Place) {
    let at = marked.find('¦').expect("a caret") as u32;
    let tex = marked.replace('¦', "");
    let read = Tex::read(&tex).unwrap_or_else(|| panic!("{tex} is not read"));
    let is_there =
        |place: &Place| place.at == at && read.boxes()[place.within.index()].name == within;
    let place = read.places().filter(is_there).last();
    let place = place.unwrap_or_else(|| panic!("no place at {marked} in {within:?}"));
    (tex, read, place)
}

fn press(marked: &str, within: BoxName, key: Key) -> Option<Deletion> {
    let (tex, read, place) = at_caret(marked, within);
    match key {
        Type(sign) => type_sign(&tex, &read, place, sign).map(Deletion::Edited),
        Backspace => Some(delete(&tex, &read, place, false)),
        Delete => Some(delete(&tex, &read, place, true)),
    }
}

/// The TeX after the edit, with `¦` at its place, and the name of the box there.
#[track_caller]
pub(super) fn shown(tex: &str, edited: &TexEdited) -> (String, BoxName) {
    let mut after = edited.made.apply(tex).expect("the edit fits");
    let read = Tex::read(&after).expect("it is read again");
    let place = edited.place;
    assert!(read.places().any(|other| other == place), "{after}");
    after.insert(place.at as usize, '¦');
    (after, read.boxes()[place.within.index()].name)
}

#[track_caller]
fn check(rows: &[(&str, BoxName, Key, &str, BoxName)]) {
    for &(before, within, key, after, then_within) in rows {
        let Some(Deletion::Edited(edited)) = press(before, within, key) else {
            panic!("{before} {key:?}: no edit");
        };
        let shown = shown(&before.replace('¦', ""), &edited);
        assert_eq!(shown, (after.to_owned(), then_within), "{before} {key:?}");
    }
}

/// `key` selects the part `selected`. Deleted, it leaves `after`.
#[track_caller]
fn check_selected(before: &str, key: Key, selected: &str, after: &str) {
    let (tex, read, _) = at_caret(before, All);
    let Some(Deletion::Select(part)) = press(before, All, key) else {
        panic!("{before} {key:?}: nothing is selected");
    };
    let range = read.parts()[part.index()].range;
    assert_eq!(
        &tex[range.start as usize..range.end as usize],
        selected,
        "{before}"
    );
    let edited = delete_part(&tex, &read, part).expect("it can be deleted");
    assert_eq!(shown(&tex, &edited).0, after, "{before}");
}

#[test]
fn the_table_of_the_spec() {
    check(&[
        ("x^2¦", Power, Type('3'), "x^{23¦}", Power),
        ("x^2¦", All, Type('3'), "x^23¦", All),
        ("x^{23¦}", Power, Backspace, "x^{2¦}", Power),
        ("x^2¦", Power, Backspace, "x^{¦}", Power),
        ("x^{¦}", Power, Backspace, "x¦", All),
        (r"\alpha¦", All, Type('x'), r"\alpha x¦", All),
        (
            r"\frac12¦",
            Denominator,
            Type('3'),
            r"\frac1{23¦}",
            Denominator,
        ),
        (r"\frac{a}{¦}", Denominator, Backspace, "a¦", All),
        (
            r"x^\frac{a+b}{¦}",
            Denominator,
            Backspace,
            "x^{a+b¦}",
            Power,
        ),
        (
            r"\alpha\frac{b}{¦}",
            Denominator,
            Backspace,
            r"\alpha b¦",
            All,
        ),
        (r"\sqrt x¦", Root, Type('y'), r"\sqrt {xy¦}", Root),
        ("a  +  b¦", All, Type('c'), "a  +  bc¦", All),
        ("a¦", All, Type('%'), r"a\%¦", All),
        (r"\text{a¦}", Text, Type('_'), r"\text{a\_¦}", Text),
        (
            r"\text{a¦}",
            Text,
            Type('^'),
            r"\text{a\textasciicircum¦}",
            Text,
        ),
        (
            r"\text{a¦}",
            Text,
            Type('~'),
            r"\text{a\textasciitilde¦}",
            Text,
        ),
    ]);
    check_selected(r"\frac{a}{b}¦", Backspace, r"\frac{a}{b}", "¦");
}

#[test]
fn signs_that_tex_uses_itself() {
    for (sign, written) in [
        ('#', r"\#"),
        ('&', r"\&"),
        ('$', r"\$"),
        ('{', r"\{"),
        ('}', r"\}"),
        ('~', r"\sim"),
    ] {
        check(&[("+¦+", All, Type(sign), &format!("+{written}¦+"), All)]);
    }
    check(&[
        ("a¦b", All, Type('~'), r"a\sim¦ b", All),
        (
            r"\text{¦b}",
            Text,
            Type('^'),
            r"\text{\textasciicircum¦ b}",
            Text,
        ),
        (r"\text{a¦}", Text, Type('/'), r"\text{a/¦}", Text),
        (r"\text{a¦}", Text, Type('$'), r"\text{a\$¦}", Text),
    ]);
}

#[test]
fn what_is_not_typed() {
    for sign in ['\\', '^', '_', ' ', '\n', '²', '\u{301}', '\u{7}'] {
        assert!(press("a¦b", All, Type(sign)).is_none(), "{sign:?}");
    }
    for sign in ['\\', '\n', '\u{301}', '≠'] {
        let typed = press(r"\text{a¦b}", Text, Type(sign));
        assert!(typed.is_none(), "{sign:?}");
    }
    let (tex, read, place) = at_caret("abc¦", All);
    let elsewhere = Place { at: 9, ..place };
    assert_eq!(type_sign(&tex, &read, elsewhere, 'x'), None);
    assert_eq!(delete(&tex, &read, elsewhere, false), Deletion::Nothing);
}

#[test]
fn a_box_without_braces_gets_them() {
    check(&[
        (r"x^\alpha¦+1", Power, Type('y'), r"x^{\alpha y¦}+1", Power),
        (r"\frac1¦2", Numerator, Type('3'), r"\frac{13¦}2", Numerator),
        (r"\frac¦12", Numerator, Type('3'), r"\frac{3¦1}2", Numerator),
        (r"\frac1¦2", Numerator, Backspace, r"\frac{¦}2", Numerator),
        (r"\hat x¦", Group, Backspace, r"\hat {¦}", Group),
        (r"\'e¦", Letters, Type('f'), r"\'{ef¦}", Letters),
    ]);
}

#[test]
fn primes() {
    check(&[
        ("x¦", All, Type('\''), "x'¦", All),
        ("x'¦", All, Type('\''), "x''¦", All),
        ("x_1¦", All, Type('\''), "x_1'¦", All),
        // Between the `'` and the power is no other place.
        ("x¦^2", All, Type('\''), "x'^¦2", Power),
        // So the next `'` is typed from there.
        ("x'^¦2", Power, Type('\''), "x''^¦2", Power),
        ("x' _{¦i}", Index, Type('\''), "x'' _{¦i}", Index),
        ("x_é '^¦2", Power, Type('\''), "x_é ''^¦2", Power),
        ("x'^{2¦}", Power, Type('\''), "x'^{2'¦}", Power),
        ("x^¦2", Power, Type('\''), "x^{'¦2}", Power),
        ("x'^{¦}", Power, Type('\''), "x'^{'¦}", Power),
        // TeX takes no `'` before an index with a power or a `'` behind it.
        ("x¦_1^2", All, Type('\''), "x_1'^¦2", Power),
        ("x¦_é ^{2}", All, Type('\''), "x_é '^{¦2}", Power),
        ("x¦_1'", All, Type('\''), "x_1''¦", All),
        ("x¦'", All, Type('\''), "x''¦", All),
        // Nor one behind a blank, so it joins the one there.
        ("x¦ '_1", All, Type('\''), "x ''_¦1", Index),
        (
            "\\color{red}¦ '_1",
            All,
            Type('\''),
            "\\color{red} ''_¦1",
            Index,
        ),
        ("x^2¦", All, Type('\''), "x^2{'}¦", All),
        ("x^2¦", Power, Type('\''), "x^{2'¦}", Power),
        ("x''¦", All, Backspace, "x'¦", All),
        ("x'¦", All, Backspace, "x¦", All),
        ("x_1'¦", All, Backspace, "x_1¦", All),
        (r"x_\alpha '¦b", All, Backspace, r"x_\alpha¦ b", All),
        ("x¦''", All, Delete, "x¦'", All),
        ("x¦'^2", All, Delete, "x¦^2", All),
        (r"\alpha¦'b", All, Delete, r"\alpha¦ b", All),
        // The caret cannot be behind the `'`, so it goes from the start of the power.
        ("x'^¦2", Power, Backspace, "x¦^2", All),
        ("x''_{¦i}", Index, Backspace, "x'_{¦i}", Index),
        ("x_é'^¦2", Power, Backspace, "x_é^¦2", Power),
        ("x'^{¦}", Power, Backspace, "x'¦", All),
    ]);
    let without = press("x_é^¦2", Power, Backspace);
    assert_eq!(without, Some(Deletion::Nothing));
}

#[test]
fn a_blank_after_a_name_is_used_again() {
    check(&[
        (r"\alpha x¦", All, Backspace, r"\alpha¦ ", All),
        (r"\alpha¦ ", All, Type('x'), r"\alpha x¦", All),
        (r"\alpha¦ b", All, Type('x'), r"\alpha x¦b", All),
        (r"\alpha¦  b", All, Type('x'), r"\alpha x¦ b", All),
        (r"\alpha¦ b", All, Type('+'), r"\alpha+¦ b", All),
        // What is typed stays in the line of the caret.
        ("\\alpha¦\nb", All, Type('x'), "\\alpha x¦\nb", All),
    ]);
}

#[test]
fn words_in_a_text() {
    check(&[
        (r"\text{a¦}", Text, Type(' '), r"\text{a ¦}", Text),
        // Two blanks would be drawn as one, and one after a name not at all.
        (r"\text{a ¦}", Text, Type(' '), r"\text{a ~¦}", Text),
        (r"\text{a¦ b}", Text, Type(' '), r"\text{a~¦ b}", Text),
        (r"\text{\ss¦}", Text, Type(' '), r"\text{\ss~¦}", Text),
        (r"\text{\ss¦ b}", Text, Type('x'), r"\text{\ss x¦b}", Text),
        (r"\text{\ss¦}", Text, Type('x'), r"\text{\ss x¦}", Text),
        (r"\text{a ¦b}", Text, Backspace, r"\text{a¦b}", Text),
        (r"\text{a  ¦b}", Text, Backspace, r"\text{a¦b}", Text),
        (r"\text{a¦ b}", Text, Delete, r"\text{a¦b}", Text),
        // The caret has to stay between the blanks, or the next word would be before both.
        (r"\text{a x¦ b}", Text, Backspace, r"\text{a {¦} b}", Group),
        // Then the braces go with the blank that they kept apart.
        (r"\text{a {¦} b}", Group, Backspace, r"\text{a¦ b}", Text),
        (r"\text{a {¦} b}", Group, Delete, r"\text{a ¦b}", Text),
        // These signs are drawn as one when they are side by side.
        (r"\text{-¦}", Text, Type('-'), r"\text{-{-}¦}", Text),
        (r"\text{-a¦-}", Text, Backspace, r"\text{-{¦}-}", Group),
        (r"\text{---¦}", Text, Backspace, r"\text{¦}", Text),
    ]);
}

#[test]
fn one_sign_goes_at_a_time() {
    check(&[
        ("a + b¦", All, Backspace, "a +¦ ", All),
        ("a +¦ b", All, Backspace, "a¦  b", All),
        ("a¦ + b", All, Delete, "a¦  b", All),
        (r"\alpha+¦b", All, Backspace, r"\alpha¦ b", All),
        // Without the blank it would be an integral.
        (r"\in+¦t", All, Backspace, r"\in¦ t", All),
        (r"\sum\limits¦_i", All, Backspace, "¦_i", All),
        (r"a\big(¦b", All, Backspace, "a¦b", All),
        (r"a\,¦b", All, Backspace, "a¦b", All),
        (r"a¦\displaystyle b", All, Delete, "a¦ b", All),
        ("ax¦^2", All, Backspace, "a¦^2", All),
    ]);
    for (tex, key) in [("¦a", Backspace), ("a¦", Delete), ("¦", Backspace)] {
        assert_eq!(press(tex, All, key), Some(Deletion::Nothing), "{tex}");
    }
    let at_the_start = press(r"\frac{¦a}{b}", Numerator, Backspace);
    assert_eq!(at_the_start, Some(Deletion::Nothing));
}

#[test]
fn a_struck_sign_is_one() {
    check(&[
        (r"a\not=¦b", All, Backspace, "a¦b", All),
        (r"a\not =¦b", All, Backspace, "a¦b", All),
        (r"a¦\not=b", All, Delete, "a¦b", All),
        (r"a\not¦=b", All, Backspace, "a¦=b", All),
        (r"a\not¦", All, Backspace, "a¦", All),
        (r"a\not{¦}b", Group, Backspace, "a¦b", All),
    ]);
    check_selected(r"a\not{=}¦b", Backspace, "{=}", "a¦b");
}

#[test]
fn braces_stay_where_a_sign_kept_two_powers_apart() {
    check(&[
        ("x^3y¦^2", All, Backspace, "x^3{¦}^2", Group),
        ("x_1y¦^2", All, Backspace, "x_1{¦}^2", Group),
        ("x^3{¦}^2", Group, Type('z'), "x^3{z¦}^2", Group),
        (
            r"x^3\frac{}{¦}^2",
            Denominator,
            Backspace,
            "x^3{¦}^2",
            Group,
        ),
    ]);
    // They cannot go, so the key is for what is before them.
    let (tex, read, place) = at_caret("x^3{¦}^2", Group);
    let Deletion::Select(part) = delete(&tex, &read, place, false) else {
        panic!("nothing is selected");
    };
    assert_eq!(read.parts()[part.index()].kind, PartKind::Scripts);
}

#[test]
fn an_empty_box_takes_its_part_away() {
    check(&[
        (r"\frac{¦}{b}+", Numerator, Delete, "¦b+", All),
        (r"\frac{ }{¦ }", Denominator, Backspace, "¦", All),
        (
            r"\frac{\alpha}{¦}b",
            Denominator,
            Backspace,
            r"\alpha¦ b",
            All,
        ),
        (r"\sqrt[¦]{x}", RootIndex, Backspace, "¦x", All),
        (r"\text{¦}", Text, Backspace, "¦", All),
        ("a{}¦b", All, Backspace, "a¦b", All),
        // Without them the blank would not show, but only as long as the name is there.
        (r"\text{a\TeX{}¦ b}", Text, Backspace, r"\text{a¦ b}", Text),
        (r"x^\frac{}{¦}", Denominator, Backspace, "x^{¦}", Power),
        ("x_1^{¦}", Power, Backspace, "x_1¦", All),
        ("x_1 ^{¦} y", Power, Backspace, "x_1¦  y", All),
        ("x^{¦}_1", Power, Backspace, "x¦_1", All),
        ("x'^{¦}", Power, Backspace, "x'¦", All),
        (r"\sum_{¦}^n", Index, Delete, r"\sum¦^n", All),
        (r"x_\alpha^{¦}b", Power, Backspace, r"x_\alpha¦ b", All),
    ]);
}

#[test]
fn what_comes_out_of_a_box_keeps_its_meaning() {
    check(&[
        // A switch would be for `+c` too.
        (
            r"\frac{\displaystyle a}{¦}+c",
            Denominator,
            Backspace,
            r"{\displaystyle a¦}+c",
            Group,
        ),
        (
            r"\frac{\color{red}{a}}{¦}+c",
            Denominator,
            Backspace,
            r"{\color{red}{a}¦}+c",
            Group,
        ),
        // The power is of all that was in the fraction.
        (
            r"\frac{a+b}{¦}^2",
            Denominator,
            Backspace,
            "{a+b¦}^2",
            Group,
        ),
        (r"\frac{a}{¦}^2", Denominator, Backspace, "a¦^2", All),
        // The engine takes the braces of a `\mod` off, so the power would be only of the `b`.
        (
            r"\frac{\mod{ab}}{¦}^2",
            Denominator,
            Backspace,
            r"{\mod{ab}¦}^2",
            Group,
        ),
        // So a power behind a `\mod` is of the last part in its box.
        (
            r"\mod{\frac{a+b}{¦}}^2",
            Denominator,
            Backspace,
            r"\mod{{a+b¦}}^2",
            Group,
        ),
        (
            r"\mod{\frac{a+b}{¦} }'",
            Denominator,
            Backspace,
            r"\mod{{a+b¦} }'",
            Group,
        ),
        (
            r"\mod{\frac{a+b}{¦}c}^2",
            Denominator,
            Backspace,
            r"\mod{a+b¦c}^2",
            Group,
        ),
        (r"x\frac{^2}{¦}", Denominator, Backspace, "x{^2¦}", Group),
        // The power was not of the `a`.
        (
            r"\left(a\middle|^2\middle|¦\right)",
            Brackets,
            Backspace,
            "a{}^2¦",
            All,
        ),
        (
            r"\left(a\middle|¦\middle|'\right)",
            Brackets,
            Backspace,
            "a¦{}'",
            All,
        ),
    ]);
}

#[test]
fn only_a_plain_sign_comes_out_of_a_box_without_braces_before_a_power() {
    // The engine would put the power over or under some of these, or give it to a piece of them. A test of the engine
    // tries all commands.
    let with_braces = [
        r"\overbrace{ab}",
        r"\underbrace{ab}",
        r"\operatorname*{ab}",
        r"\sum",
        r"\iff",
        r"\mod{ab}",
        r"\int\limits",
        r"\hat{x}",
        "∑",
        "∫\\limits",
        r"\ce{H2O}",
        "a+b",
    ];
    let without = ["a", "é", "+", r"\alpha", r"\int", "{a+b}", "% c\n a"];
    for script in ["^2", "_1", "'"] {
        for (contents, open, close) in [(&with_braces[..], "{", "}"), (&without[..], "", "")] {
            let within = if open.is_empty() { All } else { Group };
            for content in contents {
                let after = format!("{open}{content}¦{close}{script}");
                let fraction = format!(r"\frac{{{content}}}{{¦}}{script}");
                let brackets = format!(r"\left({content}\middle|¦\right){script}");
                check(&[
                    (&fraction, Denominator, Backspace, &after, within),
                    (&brackets, Brackets, Backspace, &after, within),
                ]);
            }
        }
    }
}

#[test]
fn a_comment_goes_only_with_a_selection() {
    check(&[
        ("\\frac% c\n{a}{¦}", Denominator, Backspace, "% c\na¦", All),
        ("\\frac{a}{¦% c\n}", Denominator, Backspace, "a¦% c\n", All),
        ("x^% c\n{¦}", Power, Backspace, "x¦% c\n", All),
        ("\\sum% c\n\\limits¦", All, Backspace, "¦% c\n", All),
        (
            "\\text{a % c\n ¦b}",
            Text,
            Backspace,
            "\\text{a¦% c\nb}",
            Text,
        ),
    ]);
    check_selected("\\frac% c\n{a}{b}¦", Backspace, "\\frac% c\n{a}{b}", "¦");
}

#[test]
fn built_parts_and_pieces_are_selected_first() {
    check_selected("x^2¦", Backspace, "^2", "x¦");
    check_selected("x'^2¦", Backspace, "'^2", "x¦");
    check_selected(
        r"\alpha\mathbb{R}¦b",
        Backspace,
        r"\mathbb{R}",
        r"\alpha¦ b",
    );
    check_selected(r"a¦\ce{H2O}", Delete, r"\ce{H2O}", "a¦");
    let (tex, read, _) = at_caret(r"x^\frac{a}{b}¦", Power);
    let fraction = read.parts().iter().position(|part| part.range.start == 2);
    let fraction = crate::tex::PartId(fraction.expect("the fraction") as u32);
    let edited = delete_part(&tex, &read, fraction).expect("it can be deleted");
    assert_eq!(shown(&tex, &edited), ("x^{¦}".to_owned(), Power));
}

#[test]
fn a_bracket_in_the_index_of_a_root() {
    check(&[(
        r"\sqrt[3¦]{x}",
        RootIndex,
        Type(']'),
        r"\sqrt[3{]}¦]{x}",
        RootIndex,
    )]);
}

#[test]
fn a_line_break_is_not_cut() {
    // The first half of the line break is of the command `\ `, so the caret is between both.
    let (tex, read, place) = at_caret("\\\r¦\nb", All);
    assert_eq!(type_sign(&tex, &read, place, 'x'), None);
    check(&[
        ("a\\\r¦\nb", All, Backspace, "a¦b", All),
        ("a¦\\\r\nb", All, Delete, "a¦b", All),
        ("\\alpha\\\r¦\nb", All, Backspace, "\\alpha¦ b", All),
        ("a\\\n¦b", All, Backspace, "a¦b", All),
    ]);
}

#[test]
fn a_key_in_an_empty_box_is_not_for_what_is_beside_its_part() {
    // The color would take the braces that the switch needs, so the fraction stays.
    let marked = r"\color{red}\frac{\displaystyle a}{¦}c";
    for key in [Backspace, Delete] {
        let pressed = press(marked, Denominator, key);
        assert_eq!(pressed, Some(Deletion::Nothing), "{key:?}");
    }
}

#[test]
fn a_sign_stays_where_the_rest_would_mean_something_else() {
    // Without it the color would be only for the braces, and empty braces in its place would be the ones that it takes.
    for before in [r"\color{red}x¦{b}c", r"\color{red}\not x¦{b}c"] {
        assert_eq!(press(before, All, Backspace), Some(Deletion::Nothing));
    }
}

#[test]
fn a_name_begins_apart_from_what_is_behind_it() {
    for (before, within, after) in [
        ("¦", All, r"\¦"),
        ("x¦", All, r"x\¦"),
        ("x¦ ", All, r"x\¦ "),
        ("¦alpha", All, r"\¦ alpha"),
        ("a¦ b", All, r"a\¦  b"),
        ("a¦% c\nb", All, "a\\¦ % c\nb"),
        (r"\frac{a}{¦}", Denominator, r"\frac{a}{\¦ }"),
        (r"\frac{a¦}{b}", Numerator, r"\frac{a\¦ }{b}"),
        ("x^2¦", Power, r"x^{2\¦ }"),
        ("x^¦2", Power, r"x^{\¦ 2}"),
        (r"\sqrt{¦x}", Root, r"\sqrt{\¦ x}"),
    ] {
        let (tex, read, place) = at_caret(before, within);
        let (made, at) = begin_name(&tex, &read, place).expect(before);
        let mut shown = made.apply(&tex).expect("the edit fits");
        shown.insert(at as usize, '¦');
        assert_eq!(shown, after);
    }
    let (tex, read, place) = at_caret(r"\text{a¦}", Text);
    assert_eq!(begin_name(&tex, &read, place), None);
}
