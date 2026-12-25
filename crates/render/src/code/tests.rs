use proptest::prelude::*;
use rune_highlights::Token;

use super::kinds::listed;
use super::*;

use CodeKind::{Comment, Constant, Function, Keyword, String as Text, Type};

/// What the engine takes longest for, repeated, by language. The bench has the same list.
const SLOW: [(&str, &str); 6] = [
    ("svelte", "<?php> "),
    ("wolfram", "_a"),
    ("abap", "-a"),
    ("astro", "<?php-->"),
    ("html", "<?php%>(*"),
    ("mdx", "\\``` "),
];

/// The engine's name of the language that `info` names.
fn name(info: &str) -> Option<&'static str> {
    Language::of_info(info).map(|language| language.0.name())
}

#[test]
fn the_first_word_names_the_language() {
    for (info, expected) in [
        ("rust", "rust"),
        ("Rust", "rust"),
        ("rust,ignore", "rust"),
        ("rust title=\"a\"", "rust"),
        ("  rust", "rust"),
        ("js {1,3}", "javascript"),
        ("js{1,3}", "javascript"),
        ("js:app.js", "javascript"),
        ("{.python}", "python"),
        ("{python}", "python"),
        ("{r, echo=FALSE}", "r"),
        ("c++", "cpp"),
        ("c#", "csharp"),
        ("f#", "fsharp"),
    ] {
        assert_eq!(name(info), Some(expected), "{info:?}");
    }
    for info in ["{#name .python}", "foo", "text", "plain", "", "{", "é"] {
        assert_eq!(name(info), None, "{info:?}");
    }
}

#[test]
fn names_that_the_engine_lacks_are_added() {
    let added = [
        ("node", "javascript"),
        ("python3", "python"),
        ("py3", "python"),
        ("posh", "powershell"),
        ("obj-c", "objective-c"),
        ("ndjson", "jsonl"),
        ("geojson", "json"),
        ("webmanifest", "json"),
        ("xhtml", "html"),
        ("udiff", "diff"),
        ("cfg", "ini"),
        ("conf", "ini"),
        ("shell-script", "shellscript"),
        ("nasm", "asm"),
        ("jenkinsfile", "groovy"),
        ("arduino", "cpp"),
        ("mysql", "sql"),
        ("postgresql", "sql"),
        ("postgres", "sql"),
        ("plpgsql", "sql"),
        ("sqlite", "sql"),
        ("math", "latex"),
        ("katex", "latex"),
    ];
    for (added, language) in added {
        assert_eq!(Lang::from_name(added), None, "{added}");
        let expected = Lang::from_name(language).expect("a language of the engine");
        assert_eq!(
            Language::of_info(added),
            Some(Language(expected)),
            "{added}"
        );
    }
    assert_eq!(name("NODE"), name("node"));
    assert_eq!(ADDED.len(), added.len(), "a name is not tested");
}

#[test]
fn what_is_not_code_has_no_language() {
    for info in [
        "console",
        "shellsession",
        "csv",
        "CSV",
        "tsv",
        "log",
        "asciidoc",
        "rst",
        "imba",
        "marko",
    ] {
        assert_eq!(name(info), None, "{info}");
    }
    for info in ["sh", "mermaid"] {
        assert!(name(info).is_some(), "{info}");
    }
}

/// The code of `shown`, in the language that `info` names.
fn code(info: &str, shown: &str) -> Option<Code> {
    Code::of_text(Language::of_info(info).expect("a known language"), shown)
}

/// The text of each part of `shown` that has a color, without the blanks around it, and its kind.
fn kinds(info: &str, shown: &str) -> Vec<(String, CodeKind)> {
    let code = code(info, shown).expect("some code");
    let spans = code.spans();
    let text = |range: ByteRange| &code.text()[range.start as usize..range.end as usize];
    spans
        .iter()
        .map(|span| (text(span.range).trim().to_owned(), span.kind))
        .collect()
}

/// Checks that the spans of `code` are in order, apart, and each within a line.
fn check_ranges(code: &Code) {
    let mut end = 0;
    for CodeSpan { range, .. } in code.spans() {
        assert!(range.start >= end && !range.is_empty(), "{range:?}");
        end = range.end;
        let part = code.text().get(range.start as usize..end as usize);
        let part = part.expect("a range of whole characters in the text");
        assert!(!part.contains('\n'), "{range:?} is {part:?}");
    }
}

#[test]
fn every_token_is_in_the_table() {
    for token in Token::all() {
        assert!(listed(token.name()).is_some(), "{}", token.name());
    }
}

#[test]
fn the_longest_name_counts() {
    for (name, kind) in [
        ("string.escape", Some(Constant)),
        ("string.regex", Some(Text)),
        ("selector.class", Some(Function)),
        ("selector.pseudo", Some(Keyword)),
        ("tag.component.jsx", Some(Type)),
        ("tag.jsx", Some(Keyword)),
        ("variable.special", Some(Keyword)),
        ("variable.parameter", None),
    ] {
        let listed = listed(name).expect("a listed name");
        assert_eq!(listed.kind, kind, "{name}");
    }
    assert!(listed("new.token").is_none());
}

/// Checks that `expected` is all that `kinds` gives.
fn check_kinds(info: &str, shown: &str, expected: &[(&str, CodeKind)]) {
    let kinds = kinds(info, shown);
    let kinds: Vec<_> = kinds.iter().map(|(text, kind)| (&**text, *kind)).collect();
    assert_eq!(kinds, expected, "{info}");
}

#[test]
fn common_languages_have_their_kinds() {
    check_kinds(
        "python",
        "def f(self): return 'a' # b",
        &[
            ("def", Keyword),
            ("f", Function),
            ("self", Keyword),
            ("return", Keyword),
            ("'a'", Text),
            ("# b", Comment),
        ],
    );
    check_kinds(
        "json",
        r#"{"a": [1, true, "b"]}"#,
        &[
            (r#""a""#, Function),
            ("1", Constant),
            ("true", Constant),
            (r#""b""#, Text),
        ],
    );
    check_kinds(
        "html",
        r#"<!-- a --><a href="b">c</a>"#,
        &[
            ("<!-- a -->", Comment),
            ("a", Keyword),
            ("href", Function),
            (r#""b""#, Text),
            ("a", Keyword),
        ],
    );
    check_kinds(
        "toml",
        "[b]\nc = \"d\"",
        &[("b", Function), ("c", Function), (r#""d""#, Text)],
    );
    check_kinds(
        "sql",
        "SELECT a, 1 FROM b -- c",
        &[
            ("SELECT", Keyword),
            ("1", Constant),
            ("FROM", Keyword),
            ("-- c", Comment),
        ],
    );
    check_kinds(
        "c",
        "#include <a.h>\nint x = 0;",
        &[
            ("#include", Keyword),
            ("<a.h>", Text),
            ("int", Type),
            ("0", Constant),
        ],
    );
    check_kinds("diff", "-a\n+b\n c", &[("a", Constant), ("b", Text)]);
    check_kinds(
        "latex",
        r"\frac{a}{b} % c",
        &[(r"\frac", Function), ("% c", Comment)],
    );
    check_kinds(
        "mermaid",
        "graph LR\nA-->B %% x",
        &[("graph", Keyword), ("LR", Constant), ("%% x", Comment)],
    );
}

#[test]
fn rust_has_all_six() {
    let kinds = kinds("rust", "enum E {}\nfn f() -> u8 { 1 }\n\"a\" // b");
    for (text, kind) in [
        ("enum", Keyword),
        ("E", Type),
        ("f", Function),
        ("u8", Type),
        ("1", Constant),
        ("\"a\"", Text),
        ("// b", Comment),
    ] {
        assert!(
            kinds.contains(&(text.to_owned(), kind)),
            "{text}: {kinds:?}"
        );
    }
}

#[test]
fn only_the_first_16_kb_have_colors() {
    let lines = "a=12;\n".repeat(20_000 / 6);
    let first = code("js", &lines).expect("some code");
    assert_eq!(first.text().len(), 16_379);
    assert!(first.text().ends_with(';'));

    let longer = code("js", &format!("a{lines}")).expect("some code");
    assert_eq!(longer.text().len(), 16_380);
    let last_line = longer.text().rfind('\n').expect("a line break");
    let last = longer.spans().pop().expect("a span");
    assert!(last.range.start as usize > last_line);

    let whole = "a".repeat(COLORED_BYTES);
    for shown in [whole.clone(), format!("{whole}\nlet a = 1;")] {
        let code = code("js", &shown).expect("some code");
        assert_eq!(code.text(), whole);
    }
}

#[test]
fn a_long_first_line_has_no_colors() {
    let long = "a".repeat(COLORED_BYTES + 1);
    assert!(code("js", &format!("{long}\nlet a = 1;")).is_none());
    assert!(code("js", "").is_none());
}

#[test]
fn a_long_text_has_the_lines_that_fit() {
    // Each line break is two bytes here and one in the text of the code, so this looks furthest.
    let breaks = code("js", &"\r\n".repeat(3 * COLORED_BYTES)).expect("some code");
    assert_eq!(breaks.text(), "\n".repeat(COLORED_BYTES));

    let long = "\u{20ac}".repeat(2 * COLORED_BYTES);
    for blank in [1, 2, COLORED_BYTES / 2, COLORED_BYTES] {
        let shown = format!("a{}{long}", "\r\n".repeat(blank));
        let code = code("js", &shown).expect("some code");
        assert_eq!(code.text(), format!("a{}", "\n".repeat(blank - 1)));
    }
}

#[test]
fn line_breaks_do_not_move_the_colors() {
    let shown = "a: b\r\nc: 1\rd: 2";
    let code = code("yaml", shown).expect("some code");
    assert_eq!(code.text(), "a: b\nc: 1\nd: 2");
    let spans = code.spans();
    let placed = |start, end| -> Vec<_> {
        code.placed(&spans, ByteRange::new(start, end))
            .map(|span| (span.range.start, span.range.end, span.kind))
            .collect()
    };
    assert_eq!(
        placed(0, shown.len() as u32),
        [
            (0, 1, Function),
            (3, 4, Text),
            (6, 7, Function),
            (9, 10, Constant),
            (11, 12, Function),
            (14, 15, Constant),
        ]
    );
    assert_eq!(placed(6, 10), [(0, 1, Function), (3, 4, Constant)]);
}

#[test]
fn the_slowest_inputs_end() {
    for (info, piece) in SLOW {
        let code = code(info, &piece.repeat(COLORED_BYTES / piece.len())).expect("some code");
        check_ranges(&code);
        let gives_up = ["svelte", "mdx"].contains(&info);
        assert_eq!(code.spans().is_empty(), gives_up, "{info}");
    }
}

/// Text that means something in many languages, and any other characters.
fn hostile() -> impl Strategy<Value = String> {
    let known = vec![
        "\n",
        "\r\n",
        "\r",
        "`",
        "\"",
        "'",
        "/*",
        "<a ",
        "{",
        "\\",
        "#",
        "fn",
        "\u{1f600}",
        "\0",
    ];
    let piece = prop_oneof![
        any::<char>().prop_map(String::from),
        prop::sample::select(known).prop_map(str::to_owned),
    ];
    prop::collection::vec(piece, 0..=400).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn ranges_are_in_order(
        lang in prop::sample::select(Lang::all().collect::<Vec<_>>()),
        shown in hostile(),
    ) {
        match Code::of_text(Language(lang), &shown) {
            Some(code) => check_ranges(&code),
            None => prop_assert!(shown.trim_matches(['\r', '\n']).is_empty()),
        }
    }
}
