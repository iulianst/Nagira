//! The code of a document: which language a block of it is in.

use rune_highlights::Lang;

/// A programming language that has colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Language(Lang);

/// Names that the engine lacks, each with the one that it is read as.
const ADDED: [(&str, &str); 23] = [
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

/// Names of the engine for what is not code: sessions in a shell with what the commands printed, tables and logs.
/// They are names and not languages, since the first two are names of the shell, and `sh` is code.
const NOT_CODE: [&str; 5] = ["console", "shellsession", "csv", "tsv", "log"];

impl Language {
    /// The language that the info string of a code block names.
    #[must_use]
    pub fn of_info(info: &str) -> Option<Self> {
        let word = info.trim_start().trim_start_matches(['{', '.']);
        let is_in_name = |c: char| c.is_ascii_alphanumeric() || "+#-_.".contains(c);
        let end = word.find(|c| !is_in_name(c)).unwrap_or(word.len());
        let name = &word[..end];
        if NOT_CODE
            .iter()
            .any(|other| other.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let known = ADDED
            .iter()
            .find(|(added, _)| added.eq_ignore_ascii_case(name))
            .map_or(name, |(_, known)| known);
        Lang::from_name(known)
            .filter(|&lang| lang != Lang::PLAIN)
            .map(Self)
    }
}

#[cfg(test)]
mod tests;
