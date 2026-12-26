use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::super::backslash::{STAND_IN, hide};
use super::*;

/// The lines of text in the drawing of `source`.
fn drawn_texts(source: &str) -> Vec<String> {
    let picture = drawn(source, LIGHT);
    texts(&picture).into_iter().map(str::to_owned).collect()
}

/// The ways to write a text in a flowchart, with `…` in its place.
const PLACES: [&str; 13] = [
    "A[\"…\"]",
    "A(\"…\")",
    "A([\"…\"])",
    "A[[\"…\"]]",
    "A[(\"…\")]",
    "A((\"…\"))",
    "A(((\"…\")))",
    "A{\"…\"}",
    "A{{\"…\"}}",
    "A>\"…\"]",
    "A[ \"…\" ]",
    "A[/\"…\"/]",
    "A@{ shape: docs, label: \"…\" }",
];

/// The same for an arrow.
const LINKS: [&str; 3] = ["A -->|\"…\"| B", "A -- \"…\" --> B", "A -. \"…\" .-> B"];

/// Each way for a box and an arrow, with `text` in it.
fn placed(text: &str) -> impl Iterator<Item = String> {
    let places = PLACES.iter().chain(&LINKS);
    places.map(move |place| format!("graph TD\n{}", place.replace('…', text)))
}

/// Whether one of the texts is `text`, whose lines may be apart.
fn has(texts: &[String], text: &str) -> bool {
    let joined = texts.join("\n");
    texts.iter().any(|line| line == text) || joined.contains(text)
}

#[test]
fn a_backslash_is_drawn() {
    let signs = ('!'..='~').filter(|sign| !matches!(sign, '"' | '\\' | 'n'));
    // Each sign with what it is in a text with quotes.
    let signs: Vec<(char, String)> = signs
        .map(|sign| match sign {
            '<' => (sign, "&lt;".to_owned()),
            '#' => (sign, "#35;".to_owned()),
            '&' => (sign, "&amp;".to_owned()),
            _ => (sign, sign.to_string()),
        })
        .collect();
    for place in PLACES.iter().chain(&LINKS) {
        for typed in ["\\", "#92;", "#92;#8203;"] {
            let line = |i: usize| {
                let place = place.replace('A', &format!("A{i}"));
                let place = place.replace('B', &format!("B{i}"));
                place.replace('…', &format!("C:{typed}{}ab", signs[i].1))
            };
            let source = lines("graph TD", signs.len(), line);
            let texts = drawn_texts(&source);
            for (sign, _) in &signs {
                let shown = format!("C:\\{sign}ab");
                assert!(texts.contains(&shown), "{shown} in {source}: {texts:?}");
            }
        }
    }
}

#[test]
fn a_written_backslash_is_no_mark_for_what_follows() {
    for source in placed("C:#92;new#92;#quot;x#92;#92;#92;") {
        let texts = drawn_texts(&source);
        assert!(has(&texts, "C:\\new\\\"x\\\\\\"), "{source}: {texts:?}");
    }
}

#[test]
fn backslashes_before_a_quote_mark_or_an_n() {
    for (text, shown) in [
        ("C:\\new", "C:\new"),
        ("C:\\\\new", "C:\\\new"),
        ("a\\\\\\nb", "a\\\\\nb"),
        ("say \\\"hi\\\"", "say \"hi\""),
        ("say \\\\\\\"hi", "say \\\\\"hi"),
        ("a\\\\", "a\\\\"),
        ("a\\#92;\\\\b", "a\\\\\\\\b"),
    ] {
        for source in placed(text) {
            let texts = drawn_texts(&source);
            assert!(has(&texts, shown), "{source}: {texts:?}");
        }
    }
}

/// In a text with a formula, `\n` is the start of a word of TeX.
#[test]
fn a_formula_has_no_line_break() {
    for text in [
        "$$x \\neq y$$",
        "a\\nb $$x$$",
        "$$\\nu \\\\neq$$ \\n",
        "`$$\\neq$$`",
    ] {
        let shown = text.trim_matches('`');
        for source in placed(text).filter(|source| !source.contains("@{")) {
            for source in [source.replace('"', ""), source] {
                let texts = drawn_texts(&source);
                assert!(has(&texts, shown), "{source}: {texts:?}");
            }
        }
        let texts = drawn_texts(&format!("block-beta\na[\"{text}\"]"));
        assert!(has(&texts, shown), "{texts:?}");
    }
    let one_link = drawn_texts("graph TD\nA & B -->|$$\\neq$$| C[a\\nb] --> D[$$ a\\nb]");
    assert_eq!(
        one_link.iter().filter(|text| *text == "$$\\neq$$").count(),
        2
    );
    assert!(
        has(&one_link, "a\nb") && has(&one_link, "$$ a\nb"),
        "{one_link:?}"
    );
}

/// Here two quotes are only a part of the text. The engine takes a `\` before each of them for one that makes it a sign.
#[test]
fn quotes_within_a_text_change_nothing() {
    for (text, shown) in [
        ("\"$$a$$\" \\nu b", "\"$$a$$\" \\nu b"),
        ("\"\"$$x \\neq y$$ a\\nb\"\"", "\"$$x \\neq y$$ a\\nb\""),
        ("\"a \"b\\\\\" c\"", "a \"b\\\\\" c"),
    ] {
        let texts = drawn_texts(&format!("graph TD\nA[{text}]"));
        assert_eq!(texts, [shown], "{text}");
        for title in [format!("[{text}]"), format!("[ {text} ]")] {
            let texts = drawn_texts(&format!("graph TD\nsubgraph s {title}\nA\nend"));
            assert!(has(&texts, shown), "{title}: {texts:?}");
        }
    }
}

#[test]
fn a_formula_in_the_title_of_a_subgraph_has_no_line_break() {
    for title in ["s [$$\\neq$$]", "s [ $$\\neq$$ ]", "s [\"$$\\neq$$\"]"] {
        let texts = drawn_texts(&format!("graph TD\nsubgraph {title}\nA\nend"));
        assert!(has(&texts, "$$\\neq$$"), "{title}: {texts:?}");
    }
}

/// There it is YAML first, in which `\n` is a line break and two `\` are one.
#[test]
fn a_formula_in_settings_has_line_breaks() {
    for (text, shown) in [
        ("$$x \\\\neq y$$", "$$x \\\\neq y$$"),
        ("a\\nb $$x$$", "a\nb $$x$$"),
    ] {
        for name in ["label:", "label : "] {
            let texts = drawn_texts(&format!("graph TD\nA@{{ {name}\"{text}\" }}"));
            assert!(has(&texts, shown), "{texts:?}");
        }
    }
}

#[test]
fn a_backslash_is_drawn_in_each_type() {
    for (source, shown) in [
        (
            "block-beta\na[\"C:\\temp\"] b((\"D:\\#92;\")) c<[\"E:\\x\"]>(right)",
            &["C:\\temp", "D:\\\\", "E:\\x"] as &[&str],
        ),
        (
            "sequenceDiagram\nparticipant a#92;b\na#92;b->>B: C:#92;dir\nNote over B: \"x#92;\"",
            &["a\\b", "C:\\dir", "x\\"],
        ),
        (
            "pie title C:#92;dir\n\"D:#92;new\" : 1\n\"E:\\temp\" : 2",
            &["C:\\dir", "D:\\new", "E:\\temp"],
        ),
        (
            "classDiagram\nclass A[\"C:#92;dir\"]\nA : +path D:#92;x",
            &["C:\\dir", "+path D:\\x"],
        ),
        (
            "stateDiagram-v2\nstate \"C:#92;dir\" as s\ns --> t : D#92;x",
            &["C:\\dir", "D\\x"],
        ),
        (
            "---\ntitle: C:#92;dir\n---\nmindmap\n  root((a#92;b))\n    x\\y",
            &["C:\\dir", "a\\b", "x\\y"],
        ),
    ] {
        let texts = drawn_texts(source);
        for text in shown {
            assert!(has(&texts, text), "{source}: {texts:?}");
        }
        assert_eq!(texts.join("").matches("92;").count(), 0, "{texts:?}");
    }
}

/// A name in quotes can stand without them elsewhere, so it must not be changed in one place only.
#[test]
fn names_with_a_backslash_stay_the_same_names() {
    let sankey = drawn("sankey-beta\n\"a\\b\",x,1\na\\b,y,1", LIGHT);
    let expected = drawn("sankey-beta\n\"a/b\",x,1\na/b,y,1", LIGHT);
    assert_eq!(sankey.labels.len(), expected.labels.len());
}

#[test]
fn a_long_path_is_wrapped_at_its_spaces() {
    let texts = drawn_texts("graph TD\nA[\"C:\\Program files\\My own app\\bin of all\\app.exe\"]");
    assert!(texts.len() > 1);
    assert_eq!(
        texts.join(" "),
        "C:\\Program files\\My own app\\bin of all\\app.exe"
    );
}

#[test]
fn shapes_and_text_without_quotes_are_left_alone() {
    for source in [
        "graph TD\nA[\\One\\] --> B[/Two\\] --> C[\\Three/]",
        "graph TD\nA[C:\\dir]",
        // The quotes have no end, so the engine keeps each `\`.
        "graph TD\nA[\"C:\\dir\\\"]",
        "graph TD\nA[\"C:\\dir]",
        "pie\n\"C:\\dir\" : 1",
        "%%{init: {}\n}%% pie\n\"C:\\dir\" : 1",
        "graph TD\nA[\"One\"] --> B[Two]",
        // What stands for a `\` is there already.
        "graph TD\nA[\"C:\\dir #92; \u{2020}\u{2060}\"]",
    ] {
        assert_eq!(hide(source), None, "{source}");
    }
    let picture = drawn("graph TD\nA[\"a\\b \u{2020}\u{2060}\"]", LIGHT);
    assert_eq!(texts(&picture), ["ab \u{2020}\u{2060}"]);
}

#[test]
fn a_written_backslash_makes_no_shape() {
    let texts = drawn_texts("graph TD\nA[/One#92;] --> B[#92;Two/]");
    assert!(has(&texts, "/One\\"), "{texts:?}");
    assert!(has(&texts, "\\Two/"), "{texts:?}");
}

#[test]
fn the_type_is_found_as_the_engine_finds_it() {
    for before in [
        "",
        "\n  %% graph\n",
        "%%{init: {}}%%\n",
        "%%{init: {\n}}%% ",
        "---\ntitle: a\n---\n",
        "%% x\n---\npie\n\n---\n\n",
    ] {
        for header in [
            "graph TD\n",
            "flowchart;\n",
            "graph TD;",
            "block\n",
            "block-beta\n",
        ] {
            let source = format!("{before}{header}A[\"C:\\dir\"]");
            assert_eq!(drawn_texts(&source).last().unwrap(), "C:\\dir", "{source}");
        }
    }
}

/// A quote mark in a directive opens no text of the chart behind it.
#[test]
fn quotes_in_a_directive_do_not_count() {
    let chart = "graph TD; A[\"C:\\dir\"] --> B[\\Two\\] --> C[\"Three\"]";
    for directive in ["%%{init: {'a': '\"'}}%%", "%%{init: {\n'a': '\"'}}%%"] {
        let texts = drawn_texts(&format!("{directive} {chart}"));
        assert_eq!(texts, ["C:\\dir", "Two", "Three"], "{directive}");
    }
}

#[test]
fn what_failed_does_not_name_the_stand_in() {
    let failed = |source: &str| try_draw(source, LIGHT).map(|_| ());
    assert_eq!(
        failed("a#92;b\nx"),
        Err(Failure::Type("a\\b".to_owned())),
        "a type"
    );
    assert_eq!(
        failed("graph TD\n%% \"a\\b\"\n\n??? \"\\n\" #92;"),
        Err(Failure::Line(4))
    );
}

/// The limits hold for the code itself, not for the longer copy.
#[test]
fn the_most_backslashes_are_drawn() {
    let line = |i: usize, sign: &str, count| format!("A{i}[\"{}\"]", sign.repeat(count));
    let code = |sign: &str, count| lines("graph TD", 32, |i| line(i, sign, count));
    let source = code("\\", 980);
    assert_eq!(check(&source), Ok(()));
    let copy = hide(&source).expect("a copy");
    assert_eq!(copy.matches(STAND_IN).count(), 980 * 32);
    assert_eq!(drawn_texts(&source).len(), 32);
    let breaks = try_draw(&code("a\\n", 320), LIGHT).map(|_| ());
    assert_eq!(breaks, Err(Failure::TooLarge));
}

/// Parts of a text in quotes that have to do with a `\`. An even number of them before a `"` would end the text.
const PARTS: [&str; 11] = [
    "\\",
    "\\\\",
    "a\\\"",
    "a\\\\\\\"",
    "\\n",
    "n",
    "a",
    "#92;",
    "#8203;",
    " ",
    "<br>",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The engine itself keeps each `\` in the text of an arrow.
    #[test]
    fn the_text_of_a_box_reads_as_that_of_an_arrow(parts in vec(select(PARTS.as_slice()), 0..12)) {
        // A `\` before the last quote mark would leave the text open.
        let text = format!("C{}.", parts.concat());
        // Where the lines break does not matter here, nor a sign that is not seen.
        let joined = |picture: Picture| texts(&picture).concat().replace([' ', '\u{200b}'], "");
        let drawn = draw(&format!("graph TD\nA[\"{text}\"]"), LIGHT).expect("a picture");
        // This keeps an `n` after a written `\` from making a line break.
        let text = text.replace("#92;#8203;", "#92;").replace("#92;", "\\\u{200b}");
        let arrow = format!("graph TD\nA[\" \"] -->|\"{text}\"| A");
        let svg = rune_mermaid::try_render_svg_bare(&arrow, &style(LIGHT)).expect("a drawing");
        prop_assert_eq!(joined(drawn), joined(read(&svg).expect("a picture")));
    }

    #[test]
    fn any_code_can_be_copied(
        start in select(["graph TD", "pie", "%%{", "---", ""].as_slice()),
        code in "[\\\\\"n#92;8203\n\\[é]{0,60}",
    ) {
        let source = format!("{start}\n{code}");
        if let Some(copy) = hide(&source) {
            prop_assert_eq!(copy.split('\n').count(), source.split('\n').count());
            prop_assert!(copy.contains(STAND_IN) || copy.contains("<br>"));
            prop_assert!(!copy.contains("#92;"));
        }
    }
}
