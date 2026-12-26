use nagira_markdown::split;
use proptest::prelude::*;
use rune_highlights::Token;

use super::kinds::listed;
use super::*;

use CodeKind::{Comment, Constant, Function, Keyword, String as Text, Type};

/// What the engine takes longest for, repeated, by language. The bench has the same list.
const SLOW: [(&str, &str); 9] = [
    ("scss", r"{#\#"),
    ("less", "{\"\"@@"),
    ("css", r"{<'::\'''"),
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
fn no_name_loses_its_colors() {
    for (info, language) in [
        ("python=12", "python"),
        ("js{1,3}", "javascript"),
        ("{r, echo=FALSE}", "r"),
    ] {
        assert_eq!(name(info), Some(language), "{info:?}");
    }
}

#[test]
fn a_tag_has_at_most_64_characters() {
    assert_eq!(tag_of("rust {1,3}"), "rust");
    assert_eq!(tag_of("{1,3}"), "");
    let long = "é".repeat(TAG_CHARS);
    assert_eq!(tag_of(&long), long);
    assert_eq!(tag_of(&format!("{long}é")), format!("{long}…"));
}

#[test]
fn a_piece_has_the_tag_of_its_fence() {
    let blank = " ".repeat(SEEN_OF_LINE);
    let lines = "\n".repeat(SEEN_OF_LINE);
    let long = "é".repeat(SEEN_OF_LINE);
    for (text, tag) in [
        ("```rust\nx\n```".to_owned(), Some("rust")),
        ("> ~~~\n> x".to_owned(), Some("")),
        ("```rust".to_owned(), Some("rust")),
        // However much is above the fence.
        (format!("{lines}```rust\nx\n```"), Some("rust")),
        // It is not looked for at the end of a line that is too long.
        (format!("```{blank}rust\nx\n```"), Some("")),
        ("    x".to_owned(), None),
        ("<div>`</div>".to_owned(), None),
        ("---\na: `b`\n---\n".to_owned(), None),
    ] {
        let split = split(&text);
        let found = tag_of_piece(&text, &split.pieces[0]);
        assert_eq!(found.as_deref(), tag, "{text:.20?}");
    }
    let text = format!("```{long}\nx\n```");
    let found = tag_of_piece(&text, &split(&text).pieces[0]);
    assert_eq!(found, Some(tag_of(&long)));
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
        let gives_up = ["scss", "less", "css", "svelte", "mdx"].contains(&info);
        assert_eq!(code.spans().is_empty(), gives_up, "{info}");
    }
}

/// The code of the block that the piece at `index` of `text` is in.
fn piece_code(text: &str, index: usize) -> Option<Code> {
    Code::of_piece(text, &split(text).pieces, index)
}

/// The text of each part of `text` that `part` has and that has a color in `code`, without the blanks around it, and
/// its kind.
fn kinds_in<'a>(text: &'a str, code: &Code, part: ByteRange) -> Vec<(&'a str, CodeKind)> {
    let shown = &text[part.start as usize..part.end as usize];
    let spans = code.spans();
    let text = |range: ByteRange| shown[range.start as usize..range.end as usize].trim();
    code.placed(&spans, part)
        .map(|span| (text(span.range), span.kind))
        .collect()
}

#[test]
fn a_cut_block_is_read_from_its_start() {
    let lines = "a\n".repeat(100);
    let text = format!("b\n\n```rust\n/*\n{lines}*/\nlet b = 1;\n```\n\nc");
    let pieces = split(&text).pieces;
    assert_eq!(pieces.len(), 4, "the block is cut in two");
    let mut kinds = Vec::new();
    for (index, piece) in pieces.iter().enumerate().take(3).skip(1) {
        let code = Code::of_piece(&text, &pieces, index).expect("some code");
        assert_eq!(code.text(), format!("/*\n{lines}*/\nlet b = 1;"));
        let of_piece = kinds_in(&text, &code, piece.content);
        assert!(of_piece.contains(&("a", Comment)), "piece {index}");
        kinds.extend(of_piece);
    }
    let mut expected = vec![("/*", Comment)];
    expected.extend([("a", Comment)].repeat(100));
    expected.extend([("*/", Comment), ("let", Keyword), ("1", Constant)]);
    assert_eq!(kinds, expected);
}

#[test]
fn blank_lines_at_a_cut_stay() {
    for blank in [1, 2, 64, 65, 130] {
        let lines = format!("{}{}b", "a\n".repeat(63), "\n".repeat(blank));
        let code = piece_code(&format!("```rust\n{lines}\n```"), 0).expect("some code");
        assert_eq!(code.text(), lines, "{blank} blank lines");
    }
}

#[test]
fn marks_around_the_block_are_left_out() {
    let text = "> - ~~~ rs\r\n>   let a = \"b\r\n>   c\"; // d\r\n>   ~~~";
    let code = piece_code(text, 0).expect("some code");
    assert_eq!(code.text(), "let a = \"b\nc\"; // d");
    assert_eq!(
        kinds_in(text, &code, ByteRange::new(0, text.len() as u32)),
        [
            ("let", Keyword),
            ("\"b", Text),
            ("c\"", Text),
            ("// d", Comment)
        ]
    );
}

#[test]
fn front_matter_and_html_have_a_language() {
    for (text, info) in [
        ("---\r\na: 1\r\n---\r\n", "yaml"),
        ("+++\na = 1\n+++\n", "toml"),
        ("<a b=\"c\">\n", "html"),
    ] {
        let code = piece_code(text, 0).expect("some code");
        assert_eq!(Some(code.language()), Language::of_info(info), "{text:?}");
    }
    let below = "---\na: 1\n---\n```\nlet a\n```\n";
    assert!(piece_code(below, 0).is_some());
    assert!(piece_code(below, 1).is_none());
    for text in ["    let a", "let a", "| a |\n|---|\n| b |", ""] {
        assert!(piece_code(text, 0).is_none(), "{text:?}");
    }
}

#[test]
fn the_language_of_an_open_fence_counts() {
    let text = "```rust\nlet a";
    let code = piece_code(text, 0).expect("some code");
    let whole = ByteRange::new(0, text.len() as u32);
    assert_eq!(kinds_in(text, &code, whole), [("let", Keyword)]);
}

#[test]
fn a_long_info_string_names_the_language() {
    let info = "a".repeat(3 * COLORED_BYTES);
    let code = piece_code(&format!("> ```rust {info}\n> let a"), 0).expect("some code");
    assert_eq!(code.text(), "let a");
    assert!(piece_code(&format!("> ```rust {info}\n\na"), 0).is_none());
}

#[test]
fn a_block_without_a_line_is_no_code() {
    assert!(piece_code("> > ```rust\n> a", 0).is_none());
}

#[test]
fn a_line_that_does_not_fit_ends_the_code_of_a_piece() {
    let whole = "a".repeat(COLORED_BYTES);
    let code = piece_code(&format!("> ```js\n> {whole}\n> let b;"), 0).expect("some code");
    assert_eq!(code.text(), whole);
    assert!(piece_code(&format!("> ```js\n> {whole}a\n> let b;"), 0).is_none());

    // Such a line is a piece of its own, and one after it can be short.
    let long = "\u{20ac}".repeat(3 * COLORED_BYTES);
    let text = format!("> ```js\n> let a;\n> {long}\n> let b;");
    for index in 0..3 {
        let code = piece_code(&text, index).expect("some code");
        assert_eq!(code.text(), "let a;");
    }
}

#[test]
fn the_marks_around_a_block_are_looked_at_only_so_far() {
    // 40 bytes of marks for each byte of code. The cut is at each place in a line, and at 2497 also at the end of a piece.
    let marks = "> ".repeat(20);
    for first in 2480..=2520 {
        let lines = format!("{marks}\n").repeat(COLORED_BYTES / 4);
        let text = format!(
            "{marks}```js\n{marks}{}\n{lines}{marks}```",
            "a".repeat(first)
        );
        let pieces = split(&text).pieces;
        let code = Code::of_piece(&text, &pieces, 0).expect("some code");
        let seen = code.text().len() * (marks.len() + 1);
        assert!(
            seen > SEEN_OF_BLOCK / 2 && seen < 2 * SEEN_OF_BLOCK,
            "{seen}"
        );
        let last = Code::of_piece(&text, &pieces, pieces.len() - 1).expect("some code");
        assert_eq!(last.text(), code.text());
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
