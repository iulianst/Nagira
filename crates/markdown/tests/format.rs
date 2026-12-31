//! Bold, italic and struck text, given and taken off by a command.

#[path = "common/marked.rs"]
mod marked;

use marked::{check, selected};
use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::Format::{self, Code, Emphasis, Strikethrough, Strong};
use nagira_markdown::edit::{
    Formats, Kept, Spot, State, format_state, formats_at, insert, insert_on_row, set_format,
};
use nagira_markdown::{PieceKind, split};

fn becomes(format: Format, before: &str, after: &str) {
    check(before, Some(after), |text, range| {
        set_format(text, &split(text), range, format)
    });
}

/// Checks the command, and that it goes back when it is given again.
fn switches(format: Format, before: &str, after: &str) {
    becomes(format, before, after);
    becomes(format, after, before);
}

fn stays(format: Format, before: &str) {
    check(before, None, |text, range| {
        set_format(text, &split(text), range, format)
    });
}

fn state(format: Format, marked: &str) -> State {
    let (text, range) = selected(marked);
    format_state(&text, &split(&text), range, format)
}

const ON: State = State {
    is_on: true,
    can_apply: true,
};
const OFF: State = State {
    is_on: false,
    can_apply: true,
};

#[test]
fn a_part_of_a_text_gets_a_format_and_loses_it() {
    switches(Strong, "a «b» c", "a **«b»** c");
    switches(Emphasis, "a «b» c", "a *«b»* c");
    switches(Strikethrough, "a «b» c", "a ~~«b»~~ c");
    switches(Strong, "«a b»", "**«a b»**");
    switches(Strong, "a«b»c", "a**«b»**c");
    switches(Strong, "**a** «b» c", "**a «b»** c");
    switches(Strong, "a **b «c» d** e", "a **b** «c» **d** e");
    switches(Strong, "**«a» b**", "«a» **b**");
    switches(Strong, "# a «b»\n", "# a **«b»**\n");
    switches(
        Strong,
        "> - a\n>   «b\n>   c» d\n",
        "> - a\n>   **«b\n>   c»** d\n",
    );
    switches(Strong, "«a\\\nb»\n", "**«a\\\nb»**\n");
    switches(Strong, "«a  \nb»\n", "**«a  \nb»**\n");
    switches(Strong, "a «\\*b&amp;» c", "a **«\\*b&amp;»** c");
}

#[test]
fn spaces_at_the_edge_stay_outside() {
    becomes(Strong, "a« b »c", "a« **b** »c");
    becomes(Strong, "**«a »b**", "«a »**b**");
    becomes(Strong, "a« b» **c**", "a« **b» c**");
    stays(Strong, "a« »b");
    stays(Strong, "«![d](u)»");
}

#[test]
fn text_that_has_it_in_part_gets_it_whole() {
    becomes(Strong, "«a **b** c»", "**«a b c»**");
    becomes(Strong, "a «b **c» d** e", "a **«b c» d** e");
    becomes(Strong, "**a «b** c» d", "**a «b c»** d");
    becomes(Strong, "«**a** b __c__»", "**«a b** __c»__");
    // Spaces do not count.
    becomes(Strong, "«**a** **b**»", "«a b»");
}

#[test]
fn other_formats_stay() {
    switches(Strong, "«a *b* c»", "**«a *b* c»**");
    switches(Emphasis, "**a «b» c**", "**a *«b»* c**");
    switches(Emphasis, "**«b»**", "***«b»***");
    switches(Strong, "*a«b»*", "*a**«b»***");
    switches(Strong, "«a *b» c* d", "**«a** ***b»** c* d");
    switches(Strong, "a *b «c* d»", "a *b **«c*** **d»**");
    switches(Strong, "«a ~~*b» c* d~~", "**«a** ~~***b»** c* d~~");
    becomes(Strong, "**a *b «c* d»**", "**a** ***b** «c* d»");
}

#[test]
fn links_and_code_are_formatted_whole_or_inside() {
    switches(Strong, "«a [b](u) c»", "**«a [b](u) c»**");
    switches(Strong, "a [«b» c](u)", "a [**«b»** c](u)");
    switches(Strong, "«a [b» c](u)", "**«a** [**b»** c](u)");
    switches(Strong, "«a `b` c»", "**«a `b` c»**");
    switches(Strong, "a `«b»` c", "a **`«b»`** c");
    switches(Strong, "a <«https://b.c»> d", "a **<«https://b.c»>** d");
    switches(Strong, "a [«b»] c\n\n[b]: u\n", "a **[«b»]** c\n\n[b]: u\n");
    switches(Strong, "a «<b>» c", "a **«<b>»** c");
    // Beside a letter the marks only work inside the link.
    switches(Strong, "a[«b»](u)c", "a[**«b»**](u)c");
    // A part of these has no form with a format.
    stays(Strong, "a `b«c»` d");
    stays(Strong, "a [b«c»] d\n\n[bc]: u\n");
    stays(Strong, "a <«b»> c");
    becomes(Strong, "«a `b» c`", "**«a** `b» c`");
    becomes(Strong, "«**a** `b» c`", "«a `b» c`");
}

#[test]
fn the_marks_are_those_used_nearby() {
    becomes(Strong, "__x__\n\n«b»", "__x__\n\n__«b»__");
    becomes(Strong, "«b»\n\n__x__", "__«b»__\n\n__x__");
    becomes(
        Strong,
        "**w**\n\n__x__\n\n«b»\n\n**y**",
        "**w**\n\n__x__\n\n__«b»__\n\n**y**",
    );
    becomes(Emphasis, "_x_, «b»", "_x_, _«b»_");
    becomes(Emphasis, "«b», _x_", "_«b»_, _x_");
    becomes(Strikethrough, "~x~, «b»", "~x~, ~«b»~");
    becomes(Strong, "a_b\n\n`__x__`\n\n«b»", "a_b\n\n`__x__`\n\n**«b»**");
    // Inside a word `_` does not work.
    switches(Emphasis, "_x_\n\na«b»c", "_x_\n\na*«b»*c");
    switches(Emphasis, "_x_ «b»c", "_x_ *«b»*c");
}

#[test]
fn a_format_in_underscores_goes_from_the_whole_word() {
    becomes(Emphasis, "_a«b»c_", "a«b»c");
    becomes(Emphasis, "_ab«c» def_ g", "ab«c» _def_ g");
    becomes(Strong, "__ab-c«d»__", "__ab__-c«d»");
}

#[test]
fn text_without_a_form_stays_as_it_was() {
    becomes(Strong, "a«\"x\"»b", "a«\"**x**\"»b");
    stays(Strong, "a«\"»b");
    // The second time it goes off, although the quotes never got it.
    becomes(Strong, "a«\"**x**\"»b", "a«\"x\"»b");
    becomes(Strong, "**a.«b»**", "**a**.«b»");
    becomes(Strong, "«c a** b **c»", "**«c a**** **b** ****c»**");
    // Without the marks this would be a list, a heading or a rule.
    stays(Strong, "**«1.»** a");
    stays(Strong, "x\n**«---»**");
    stays(Strong, "**«#»**");
    becomes(Strong, "**«1. a»**", "**«1.** a»");
    becomes(Strong, "**«[a]: u»**", "**«[a]:** u»");
    assert!(!state(Strong, "**«1.»** a").can_apply);
}

#[test]
fn text_becomes_inline_code_and_text_again() {
    switches(Code, "a «b» c", "a `«b»` c");
    switches(Code, "a«b»c", "a`«b»`c");
    switches(Code, "«a b\nc»", "`«a b\nc»`");
    switches(Code, "> «a\n> b» c", "> `«a\n> b»` c");
    becomes(Code, "a `b «c» d` e", "a `b` «c» `d` e");
    switches(Code, "a « b c» d", "a « `b c»` d");
    switches(Code, "a b|c d", "a `b|c` d");
    // Code beside other code is one with it, but a space between them is not code.
    becomes(Code, "a `b`«c» d", "a `b«c»` d");
    becomes(Code, "a``b``«c»`d` e", "a``b«c»d`` e");
    becomes(Code, "a `b` «c» d", "a `b` `«c»` d");
    becomes(Code, "«a `b` c»", "`«a b c»`");
    becomes(Code, "«`a` `b`»", "«a b»");
}

#[test]
fn inline_code_holds_the_characters_that_show() {
    becomes(Code, "«\\*a&amp;»", "`«*a&»`");
    becomes(Code, "`«*a»`", "«*a»");
    switches(Code, "«a`b»", "``«a`b»``");
    switches(Code, "«a``b»", "`«a``b»`");
    switches(Code, "a «`» b", "a `` «`» `` b");
    becomes(Code, "a «<b>» c", "a `«<b>»` c");
}

#[test]
fn inline_code_of_only_spaces_stays() {
    switches(Code, "` ` «a»", "` ` `«a»`");
    switches(Code, "b `  ` «a» c", "b `  ` `«a»` c");
    switches(Code, "«a» ` ` b", "`«a»` ` ` b");
    becomes(Code, "«# `x`\n\n# ` `»\n", "«# x\n\n# ` `»\n");
    becomes(Code, "«a ` ` b»", "`«a   b»`");
    assert_eq!(state(Code, "` ` a|"), OFF);
    assert_eq!(state(Strong, "` ` a|"), OFF);
}

#[test]
fn inline_code_is_split_at_other_marks() {
    switches(Code, "«a **b** c»", "`«a` **`b`** `c»`");
    switches(Code, "«a *b» c*", "`«a` *`b»` c*");
    switches(Code, "a [«b»](u)", "a [`«b»`](u)");
    switches(Code, "«a [b» c](u)", "`«a` [`b»` c](u)");
    switches(Code, "«a ![b](u) c»", "`«a` ![b](u) `c»`");
    switches(Code, "«a  \nb»", "`«a`  \n`b»`");
    switches(Code, "«a \nb»", "`«a` \n`b»`");
    becomes(Code, "«a <https://b.c>»", "`«a` <https://b.c»>");
    stays(Code, "a [«b»]\n\n[b]: u");
}

#[test]
fn code_that_would_be_read_as_markdown_stays_code() {
    for text in [
        "`«*a*»`",
        "`«*a* b»`",
        "`«&amp;»`",
        "`«<b>»`",
        "`«1. a»`",
        "`«\\*»`",
        "`«[x](u)»`",
    ] {
        stays(Code, text);
        let expected = State {
            is_on: true,
            can_apply: false,
        };
        assert_eq!(state(Code, text), expected, "{text}");
    }
    becomes(Code, "«`*a*` `b`»", "`«*a*` b»");
    becomes(Code, "`*«a»*`", "`*`«a»`*`");
}

#[test]
fn every_block_with_text_changes() {
    becomes(
        Strong,
        "«a\n\n| b |\n|---|\n\n- c\n  - d\n\n---\n\n```\ne\n```\n\n    f\n\n<p>\n\n[g]: h\n\n# i» j\n",
        "**«a**\n\n| b |\n|---|\n\n- **c**\n  - **d**\n\n---\n\n```\ne\n```\n\n    f\n\n<p>\n\n[g]: h\n\n# **i»** j\n",
    );
    becomes(Strong, "«a\n\n**b**\n\nc»\n", "**«a**\n\n**b**\n\n**c»**\n");
    becomes(Strong, "«**a**\n\n**b**»\n", "«a\n\nb»\n");
    // An end in a block that does not change stays where it is.
    becomes(
        Strong,
        "```\n«a\n```\n\nb\n\n---\n»\nc\n",
        "```\n«a\n```\n\n**b**\n\n---\n»\nc\n",
    );
    stays(Strong, "```\n«a»\n```\n");
    // One that cannot change does not keep the others from it.
    becomes(Strong, "«**1.** a\n\n**b**»\n", "**«1. a**\n\n**b**»\n");
}

#[test]
fn a_caret_stands_for_the_word_around_it() {
    switches(Strong, "a b|c d", "a **b|c** d");
    switches(Strong, "a don|'t d", "a **don|'t** d");
    switches(Strong, "a b|*c* d", "a **b|*c*** d");
    for beside in ["a |b", "a| b", "|a", "a|", "a\n\n|\n\nb", "|"] {
        stays(Strong, beside);
        assert_eq!(state(Strong, beside), OFF, "{beside:?}");
    }
    assert_eq!(state(Strong, "**a b|** c"), ON);
    assert_eq!(state(Strong, "```\na |\n```"), State::default());
    assert_eq!(state(Strong, "a **b|c** d"), ON);
}

#[test]
fn the_state_says_what_the_command_does() {
    assert_eq!(state(Strong, "a «b» c"), OFF);
    assert_eq!(state(Strong, "«**a** *b*»"), OFF);
    assert_eq!(state(Strong, "«**a** **b**»"), ON);
    assert_eq!(state(Strong, "```\n«a»\n```"), State::default());
}

#[test]
fn a_mixed_line_ending_and_a_bom_stay() {
    let text = "\u{feff}a\r\nb\n\nc\r\rd";
    let range = ByteRange::new(3, text.len() as u32);
    let shifted = set_format(text, &split(text), range, Strong).expect("it changes");
    let after = shifted.edited.made.apply(text).expect("the range fits");
    assert_eq!(after, "\u{feff}**a\r\nb**\n\n**c**\r\r**d**");
}

/// Types `new` at the `|`, one character after the other, after switching `format`.
fn types(before: &str, format: Format, new: &str, after: &str) {
    check(before, Some(after), |text, range| {
        let mut text = text.to_owned();
        let old = text.clone();
        let mut caret = range.start;
        let mut kept = None;
        for character in new.chars().map(String::from) {
            let split = split(&text);
            let spot = Spot::find(&text, LineEnding::Lf, &split, caret);
            let mut now = kept.take().unwrap_or_else(|| {
                let before = Kept::default();
                let formats = spot.map_or(Formats::default(), |at| formats_at(at, caret, &before));
                Kept {
                    formats: Some(formats.switched(format, &text, &split, caret)),
                    ..before
                }
            });
            let at = ByteRange::new(caret, caret);
            let edited = match spot {
                Some(spot) => insert(spot, at, &character, &now),
                None => insert_on_row(&text, LineEnding::Lf, &split, caret, &character, &now),
            };
            if let Some(edited) = edited {
                text = edited.made.apply(&text).expect("the range fits");
                caret = edited.caret;
                now = edited.kept;
            }
            kept = Some(now);
        }
        let whole = nagira_core::Replacement {
            range: ByteRange::new(0, old.len() as u32),
            text,
        };
        Some(nagira_markdown::edit::Shifted {
            edited: nagira_markdown::edit::Edited {
                made: whole,
                caret,
                kept: Kept::default(),
            },
            range: ByteRange::new(caret, caret),
        })
    });
}

#[test]
fn text_typed_next_gets_the_switched_format() {
    types("a |", Strong, "bc", "a **bc|**");
    types("a |", Strong, "b c", "a **b c|**");
    let nearest = "**p**\n\n__a__ c __b|__";
    types("**p**\n\n__a__ c |", Strong, "b", nearest);
    types(
        "**p**\n\n|\n\n__a__",
        Strong,
        "b",
        "**p**\n\n**b|**\n\n__a__",
    );
    types("a |", Strong, "b ", "a **b** |");
    types("a|", Strong, " b", "a **b|**");
    types("a| c", Strikethrough, "bc", "a~~bc|~~ c");
    types("**a|**", Strong, "b", "**a**b|");
    types("**a |b**", Strong, "x", "**a** x|**b**");
    types("a\n\n|\n\nb", Emphasis, "xy", "a\n\n*xy|*\n\nb");
    types("|", Emphasis, "x y", "*x y|*");
    types("- |", Emphasis, "x y", "- *x y|*");
    types("_x_ a|", Emphasis, "b", "_x_ a*b|*");
    types("_x_ |", Emphasis, "b", "_x b|_");
    // The marks of the text beside it would cross those around it.
    types("a *b|* **c**", Strong, "x", "a *b**x|*** **c**");
    types("a |", Code, "bc", "a `bc|`");
    types("a|", Code, "b c", "a`b c|`");
    types("a |", Code, "`b", "a `` `b| ``");
    types("**a |b**", Code, "xy", "**a `xy|`b**");
    types("`a`|", Code, "bc", "`abc|`");
    types("`a |b`", Code, "xy", "`a `xy|`b`");
    types("a\n\n|\n\nb", Code, "xy", "a\n\n`xy|`\n\nb");
    types("|", Code, "x y", "`x y|`");
    types("- |", Code, "`x", "- `` `x| ``");
    // Other formats do not end the code around the caret.
    types("`a |b`", Strong, "xy", "`a xy|b`");
}

#[test]
fn the_text_of_a_task_gets_a_format() {
    switches(Strong, "- [ ] buy «milk»\n", "- [ ] buy **«milk»**\n");
    switches(
        Emphasis,
        "> 1. [x] «a»\n>    b\n",
        "> 1. [x] *«a»*\n>    b\n",
    );
    switches(
        Code,
        "- a\n  - [ ] b\n    «c»\n",
        "- a\n  - [ ] b\n    `«c»`\n",
    );
    switches(Strikethrough, "- [ ] # «a»\n", "- [ ] # ~~«a»~~\n");
    switches(Strong, "- [ ] a\n\n  «b»\n", "- [ ] a\n\n  **«b»**\n");
}

#[test]
fn a_paragraph_does_not_grow_out_of_being_one() {
    let text = "a **b** ".repeat(1500) + "end\n";
    let split_before = split(&text);
    let range = ByteRange::new(0, text.len() as u32);
    assert_eq!(format_state(&text, &split_before, range, Code), OFF);
    let made = set_format(&text, &split_before, range, Code).expect("a change");
    let after = made.edited.made.apply(&text).expect("the text");
    assert!(after.len() > text.len());
    let kinds: Vec<_> = split(&after)
        .pieces
        .iter()
        .map(|piece| piece.kind)
        .collect();
    assert_eq!(kinds, [PieceKind::Paragraph]);
}

#[test]
fn text_behind_a_price_gets_no_marks() {
    // They would make a formula of `$5-$`.
    for format in [
        Format::Strong,
        Format::Emphasis,
        Format::Strikethrough,
        Format::Code,
    ] {
        stays(format, "From $5-$«10» a day");
        stays(format, "Set $HOME/$«USER» now");
    }
}
