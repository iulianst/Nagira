//! Which kind each token of the engine is.

use std::sync::LazyLock;

use rune_highlights::Token;

use super::CodeKind;

/// A row of the table: names of tokens, and the kind that they are.
#[derive(Debug)]
pub(super) struct Listed {
    names: &'static [&'static str],
    /// `None` if they have the color of the text.
    pub(super) kind: Option<CodeKind>,
}

/// Each name stands for all that start with it and a dot too, unless they are listed themselves. Names without a color
/// are here as well, so that a test finds a token that a later engine adds.
const TABLE: [Listed; 7] = [
    Listed {
        names: &["comment"],
        kind: Some(CodeKind::Comment),
    },
    Listed {
        names: &[
            "keyword",
            "variable.special",
            "tag",
            "preproc",
            "selector",
            "title",
        ],
        kind: Some(CodeKind::Keyword),
    },
    Listed {
        names: &["string", "text.literal", "link_uri", "diff.plus"],
        kind: Some(CodeKind::String),
    },
    Listed {
        names: &[
            "number",
            "boolean",
            "constant",
            "string.escape",
            "label",
            "diff.minus",
        ],
        kind: Some(CodeKind::Constant),
    },
    Listed {
        names: &[
            "function",
            "property",
            "attribute",
            "selector.class",
            "selector.id",
            "link_text",
        ],
        kind: Some(CodeKind::Function),
    },
    Listed {
        names: &[
            "type",
            "constructor",
            "enum",
            "variant",
            "tag.component.jsx",
        ],
        kind: Some(CodeKind::Type),
    },
    Listed {
        names: &[
            "none",
            "variable",
            "operator",
            "punctuation",
            "namespace",
            "embedded",
            "emphasis",
            "text.jsx",
            "markup.strikethrough",
            "hint",
            "predictive",
            "primary",
            "background",
            "foreground",
        ],
        kind: None,
    },
];

/// The kind of each token, by its index.
static KINDS: LazyLock<[Option<CodeKind>; Token::COUNT]> = LazyLock::new(|| {
    let mut kinds = [None; Token::COUNT];
    for token in Token::all() {
        kinds[token.index()] = listed(token.name()).and_then(|listed| listed.kind);
    }
    kinds
});

/// The kind that `token` is, if it has a color.
pub(super) fn kind_of(token: Token) -> Option<CodeKind> {
    KINDS[token.index()]
}

/// The row of the table for the token `name`: the one with the longest name that stands for it.
pub(super) fn listed(name: &str) -> Option<&'static Listed> {
    let mut name = name;
    loop {
        let row = TABLE.iter().find(|row| row.names.contains(&name));
        if row.is_some() {
            return row;
        }
        (name, _) = name.rsplit_once('.')?;
    }
}
