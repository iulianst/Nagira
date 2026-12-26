//! Finds a heading by its name, which is the one that GitHub gives it.

use std::collections::HashMap;

use nagira_core::signs::is_word_sign;
use nagira_markdown::Inline;

use crate::{Item, Role};

/// The number of the item that is the heading with this name. Its case counts only when no heading has the name as it is.
#[must_use]
pub fn heading_named(items: &[Item], name: &str) -> Option<usize> {
    let caseless = without_case(name);
    let mut in_other_case = None;
    for (index, own) in names(items) {
        if own == name {
            return Some(index);
        }
        if in_other_case.is_none() && without_case(&own) == caseless {
            in_other_case = Some(index);
        }
    }
    in_other_case
}

/// `text` in lower case, with one letter for both small sigmas: either can stand for `Σ`.
fn without_case(text: &str) -> String {
    text.to_lowercase().replace('ς', "σ")
}

/// The names of the headings in `items`, each with the number of its item. No two are the same.
fn names(items: &[Item]) -> impl Iterator<Item = (usize, String)> {
    let mut numbers = HashMap::new();
    items.iter().enumerate().filter_map(move |(index, item)| {
        let Item::Row(row) = item else {
            return None;
        };
        let text = row.name.as_deref().unwrap_or(&row.text);
        let is_heading = matches!(row.role, Role::Heading(_));
        is_heading.then(|| (index, free_name(own_name(text), &mut numbers)))
    })
}

/// The name for a heading with this text, if no other has it.
fn own_name(text: &str) -> String {
    // Each letter by itself, as GitHub does: `Σ` is `σ` at the end of a word too.
    let lower = text.chars().flat_map(char::to_lowercase);
    let signs = lower.filter_map(|c| match c {
        ' ' => Some('-'),
        '-' | '_' => Some(c),
        _ => is_word_sign(c).then_some(c),
    });
    signs.collect()
}

/// `name`, or the first of `name-1`, `name-2` and so on that is free. `numbers` has each name that is taken, with the
/// last number that was put behind it, so that no search starts from 1 again.
fn free_name(name: String, numbers: &mut HashMap<String, u32>) -> String {
    let Some(&last) = numbers.get(&name) else {
        numbers.insert(name.clone(), 0);
        return name;
    };
    let mut number = last;
    let free = loop {
        number += 1;
        let next = format!("{name}-{number}");
        if !numbers.contains_key(&next) {
            break next;
        }
    };
    numbers.insert(name, number);
    numbers.insert(free.clone(), 0);
    free
}

/// The text of a heading that its name is made of, if that is not all of it: images, tags and the line breaks in formulas
/// do not count.
pub(crate) fn name_text(inlines: &[Inline<'_>]) -> Option<String> {
    if !inlines.iter().any(has_unnamed) {
        return None;
    }
    let mut text = String::new();
    push_named(inlines, &mut text);
    Some(text)
}

/// Whether `inline` is or has an image, a tag or a formula with a line break.
fn has_unnamed(inline: &Inline<'_>) -> bool {
    match inline {
        Inline::Html(_) | Inline::Image { .. } => true,
        Inline::Emphasis { inlines }
        | Inline::Strong { inlines }
        | Inline::Strikethrough { inlines }
        | Inline::Link { inlines, .. } => inlines.iter().any(has_unnamed),
        // The text of the row has a space for the line break.
        Inline::Math { source, .. } => source.contains('\n'),
        Inline::Text(_) | Inline::Code(_) => false,
    }
}

fn push_named(inlines: &[Inline<'_>], text: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(own) | Inline::Code(own) => text.push_str(own),
            Inline::Math { source, .. } => text.push_str(source),
            Inline::Emphasis { inlines }
            | Inline::Strong { inlines }
            | Inline::Strikethrough { inlines }
            | Inline::Link { inlines, .. } => push_named(inlines, text),
            Inline::Html(_) | Inline::Image { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests;
