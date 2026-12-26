//! What the parts of a chart are called, and where they are in the code.

use std::collections::HashMap;

use nagira_core::ByteRange;

use super::{Kind, Link, Mention, slice};
use crate::flowchart::{Arrow, Chart, LinkAt, MentionAt, Subgraph};

impl Subgraph {
    /// Its name for Mermaid. There `subgraph "s"` and `subgraph "s" [Title]` have the name `s`.
    pub(super) fn name_in_mermaid<'a>(&'a self, code: &'a str) -> Option<&'a str> {
        let title = slice(code, self.title);
        let name = self.name.as_deref();
        let Some(quoted) = name.unwrap_or(title).strip_prefix('"') else {
            return name;
        };
        let own = quoted.trim_matches(['"', '`']);
        // With a blank in it or behind it, it is only a title.
        let is_title = own.contains(char::is_whitespace)
            || code[self.title.end as usize..].starts_with([' ', '\t']);
        (name.is_some() || !is_title).then_some(own.trim())
    }
}

impl Chart {
    /// The subgraphs by the names that they have for Mermaid.
    pub(super) fn named_subgraphs<'a>(&'a self, code: &'a str) -> HashMap<&'a str, &'a Subgraph> {
        // If more have the same name, Mermaid knows it from the end of the first one on.
        let subgraphs = self.subgraphs.iter().rev();
        let named = subgraphs.filter_map(|own| Some((own.name_in_mermaid(code)?, own)));
        named.collect()
    }

    /// The name of `arrow`. For Mermaid the name of a link is that of the arrow from the last box before it to the first one
    /// behind it.
    pub(super) fn arrow_name(&self, arrow: &Arrow) -> Option<ByteRange> {
        let LinkAt { statement, link } = arrow.link;
        let Kind::Chain { groups, links } = &self.statements.get(statement as usize)?.kind else {
            return None;
        };
        let is_last = arrow.members[0] as usize + 1 == groups.get(link as usize)?.len();
        let name = links.get(link as usize)?.name;
        name.filter(|_| is_last && arrow.members[1] == 0)
    }

    /// The box named at `at`.
    pub(super) fn mention(&self, at: MentionAt) -> Option<&Mention> {
        let Kind::Chain { groups, .. } = &self.statements.get(at.statement as usize)?.kind else {
            return None;
        };
        groups.get(at.group as usize)?.get(at.member as usize)
    }

    pub(super) fn link(&self, at: LinkAt) -> Option<&Link> {
        let Kind::Chain { links, .. } = &self.statements.get(at.statement as usize)?.kind else {
            return None;
        };
        links.get(at.link as usize)
    }
}
