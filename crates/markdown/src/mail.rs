//! Finds plain mail addresses, such as `a@b.c`, in the finished tree. The rules are those of "Autolinks (extension)" in
//! the GFM specification, but letters of all scripts count: a part of an address would be the address of somebody else.

use std::borrow::Cow;
use std::ops::Range;
use std::{mem, slice};

use nagira_core::signs::{is_mark, is_word_sign};

use crate::{Block, Inline, flatten_text};

/// Makes links of the mail addresses in the texts of `blocks` that are in no link, image, code or HTML.
pub(crate) fn link_mails(blocks: &mut [Block<'_>]) {
    for block in blocks {
        match block {
            Block::Heading { inlines, .. } | Block::Paragraph { inlines, .. } => {
                link_in(inlines, &mut Word::default());
            }
            Block::Quote { blocks, .. } => link_mails(blocks),
            Block::List { items, .. } => {
                for item in items {
                    link_mails(&mut item.blocks);
                }
            }
            Block::Table { head, rows, .. } => {
                for cell in head.iter_mut().chain(rows.iter_mut().flatten()) {
                    link_in(cell, &mut Word::default());
                }
            }
            Block::CodeBlock { .. } | Block::ThematicBreak { .. } => {}
        }
    }
}

/// What a `://` makes of a word: no mail address starts after it, as in `ssh://git@a.b`.
const SCHEME_END: &str = "://";

/// The word that a leaf has been read up to.
#[derive(Default)]
struct Word {
    /// How much of the `://` it has. The rest can be in the next text.
    scheme_len: usize,
}

impl Word {
    fn has_scheme(&self) -> bool {
        self.scheme_len == SCHEME_END.len()
    }

    /// Goes on behind `c`.
    fn pass(&mut self, c: char) {
        if c.is_whitespace() {
            self.scheme_len = 0;
        } else if !self.has_scheme() {
            let is_next = SCHEME_END[self.scheme_len..].starts_with(c);
            self.scheme_len = match c {
                _ if is_next => self.scheme_len + 1,
                ':' => 1,
                _ => 0,
            };
        }
    }

    fn pass_all(&mut self, text: &str) {
        text.chars().for_each(|c| self.pass(c));
    }
}

fn link_in(inlines: &mut Vec<Inline<'_>>, word: &mut Word) {
    let mut texts = Vec::new();
    for mut inline in mem::take(inlines) {
        if let Inline::Text(text) = inline {
            texts.push(text);
            continue;
        }
        push_texts(&mut texts, word, inlines);
        match &mut inline {
            Inline::Emphasis { inlines }
            | Inline::Strong { inlines }
            | Inline::Strikethrough { inlines } => link_in(inlines, word),
            _ => word.pass_all(&flatten_text(slice::from_ref(&inline))),
        }
        inlines.push(inline);
    }
    push_texts(&mut texts, word, inlines);
}

/// Moves `texts`, which touch, to `out`, with links for the mail addresses in them.
fn push_texts<'a>(texts: &mut Vec<Cow<'a, str>>, word: &mut Word, out: &mut Vec<Inline<'a>>) {
    if !texts.iter().any(|text| text.contains('@')) {
        for text in texts.drain(..) {
            word.pass_all(&text);
            out.push(Inline::Text(text));
        }
        return;
    }
    let all = texts.concat();
    let mails = mails(&all, word);
    if mails.is_empty() {
        out.extend(texts.drain(..).map(Inline::Text));
        return;
    }
    texts.clear();
    let own = |range: Range<usize>| Inline::Text(all[range].to_owned().into());
    let mut at = 0;
    for mail in mails {
        if at < mail.start {
            out.push(own(at..mail.start));
        }
        at = mail.end;
        out.push(Inline::Link {
            dest: format!("mailto:{}", &all[mail.clone()]).into(),
            inlines: vec![own(mail)],
        });
    }
    if at < all.len() {
        out.push(own(at..all.len()));
    }
}

/// The mail addresses in `text`, in one pass.
fn mails(text: &str, word: &mut Word) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    // Where the name before the next `@` starts.
    let mut start = 0;
    for (at, c) in text.char_indices() {
        word.pass(c);
        // Within the last address.
        if at < start {
            continue;
        }
        if c == '@' {
            let site_start = at + 1;
            let site = (start < at && !word.has_scheme()).then(|| site_len(&text[site_start..]));
            if let Some(len) = site.flatten() {
                found.push(start..site_start + len);
                start = site_start + len;
            } else {
                start = site_start;
            }
        } else if !is_word_sign(c) && !"._-+".contains(c) {
            start = at + c.len_utf8();
        }
    }
    found
}

/// How long the site of a mail address is that starts `text`.
fn site_len(text: &str) -> Option<usize> {
    let end = text.find(|c| !is_word_sign(c) && !"-._".contains(c));
    // A full stop at the end is not of the address.
    let site = text[..end.unwrap_or(text.len())].trim_end_matches('.');
    let is_whole = site.contains('.') && site.split('.').all(|part| !part.is_empty());
    // `react@18.2.0` is a version.
    let is_letter = |c: char| is_word_sign(c) && !c.is_numeric();
    (is_whole && site.trim_end_matches(is_mark).ends_with(is_letter)).then_some(site.len())
}
