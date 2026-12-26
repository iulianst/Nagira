use super::*;
use crate::split;

fn name(info: &str) -> Option<&str> {
    language_name(info).map(|name| &info[name])
}

#[test]
fn the_name_is_the_first_word() {
    for (info, expected) in [
        ("rs", "rs"),
        ("rust {1,3}", "rust"),
        ("rust,ignore", "rust"),
        ("rust title=\"a\"", "rust"),
        ("{.python}", "python"),
        ("python=12", "python"),
        ("{r, echo=FALSE}", "r"),
        ("js:app.js", "js"),
        ("Objective-C", "Objective-C"),
        ("  js x", "js"),
        ("js{1,3}", "js"),
        ("中文", "中文"),
        (r"c\+\+", "c"),
        ("c++", "c++"),
    ] {
        assert_eq!(name(info), Some(expected), "{info:?}");
    }
    assert_eq!(language_name("  js x"), Some(2..4));
}

#[test]
fn no_name() {
    for info in [
        "",
        " \t ",
        "{1,3}",
        "title=\"a\"",
        "{#id .python}",
        "diff='a'",
        "{ .rs}",
        "{1c}",
        "{",
        "é=\"",
    ] {
        assert_eq!(name(info), None, "{info:?}");
    }
}

/// The code of the first block of `text`.
fn code(text: &str) -> String {
    code_of(text, &split(text).pieces, 0)
}

#[test]
fn code_has_only_its_own_text() {
    assert_eq!(
        code("> - ~~~ rs\r\n>     a\r\n>\r\n>   b\r\n>   ~~~"),
        "  a\n\nb"
    );
    assert_eq!(code("```\ra\rb\r```"), "a\nb");
    assert_eq!(code("---\r\na: 1\r\nb: 2\r\n---\r\n"), "a: 1\nb: 2");
    assert_eq!(code("    a\n\n      b\n"), "a\n\n  b");
    assert_eq!(code("```\na\0\n```"), "a\u{fffd}");
}

#[test]
fn code_of_a_block_in_pieces_is_whole() {
    let lines = "a\n\n".repeat(200);
    let text = format!("> ```\n> {}\n> ```\n> b", lines.replace('\n', "\n> "));
    let pieces = split(&text).pieces;
    assert!(pieces.len() > 4, "the block is cut");
    assert_eq!(code_of(&text, &pieces, 0), lines);
}

#[test]
fn code_of_an_open_block() {
    assert_eq!(code("~~~\na\n\n\n"), "a\n\n");
    assert_eq!(code("~~~\na"), "a");
    assert_eq!(code("```\n\n```"), "");
    assert_eq!(code("```"), "");
    assert_eq!(code("```\n```"), "");
    assert_eq!(code("```\n"), "");
    assert_eq!(code(""), "");
}
