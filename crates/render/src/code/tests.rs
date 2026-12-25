use super::*;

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
