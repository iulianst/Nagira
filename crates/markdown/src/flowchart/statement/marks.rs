//! The marks behind the name of a box: brackets with a text, or `@{ }`.

use super::{Broken, Cursor, Marks, quote_len};
use crate::flowchart::Shape;
use crate::flowchart::label::{Site, shown};
use crate::flowchart::lines::{Span, close};

/// The marks at the cursor, which goes behind them.
pub(super) fn marks(cursor: &mut Cursor<'_>) -> Result<Option<Marks>, Broken> {
    let own = cursor.own.from(cursor.at);
    let marks = if own.text.starts_with("@{") {
        named_shape(own)?
    } else if own.text.starts_with(['[', '(', '{', '>']) {
        match exact_marks(own) {
            Some(marks) => marks,
            None => loose_marks(own)?,
        }
    } else {
        return Ok(None);
    };
    cursor.at += marks.range.len() as usize;
    Ok(Some(marks))
}

/// `@{ shape: docs, label: "Papers" }`
fn named_shape(own: Span<'_>) -> Result<Marks, Broken> {
    const OPENER: usize = "@{".len();
    let end = close(&own.text[OPENER..], Some("{"), "}", quote_len).ok_or(Broken::Unclosed)?;
    let mut marks = Marks {
        range: own.part(0..OPENER + end + 1).range(),
        shape: Shape::Named(String::new()),
        text: None,
        shape_name: None,
        has_picture: false,
    };
    for setting in settings(own.part(OPENER..OPENER + end)) {
        let Some(colon) = setting.text.find(':') else {
            continue;
        };
        let value = setting.from(colon + 1).trimmed();
        match setting.text[..colon].trim() {
            "shape" => {
                marks.shape = Shape::Named(value.text.trim_matches('"').to_ascii_lowercase());
                marks.shape_name = Some(value.range());
            }
            "label" => marks.text = Some(value.range()),
            "icon" | "img" => marks.has_picture = true,
            _ => {}
        }
    }
    Ok(marks)
}

/// What is between the commas outside quotes.
fn settings(own: Span<'_>) -> Vec<Span<'_>> {
    let mut all = Vec::new();
    let mut rest = own;
    while let Some(comma) = close(rest.text, None, ",", quote_len) {
        all.push(rest.part(0..comma));
        rest = rest.from(comma + 1);
    }
    all.push(rest);
    all
}

/// Brackets as they should be.
fn exact_marks(own: Span<'_>) -> Option<Marks> {
    let marks = |shape, text: Span<'_>, end| Marks {
        range: own.part(0..end).range(),
        shape,
        text: Some(text.range()),
        shape_name: None,
        has_picture: false,
    };
    if own.text.starts_with("[/") || own.text.starts_with("[\\") {
        let (opener, inner) = own.text.split_at(2);
        let end = 2 + close(inner, Some("["), "]", quote_len)?;
        // The sign before the `]` is ASCII or fits no shape.
        let closer = own.text.get(end - 1..=end)?;
        let shape = Shape::with_marks(opener, closer)?;
        // In `[/]` the two marks would share their sign.
        let text = own.text.get(2..end - 1).map(|_| own.part(2..end - 1))?;
        return Some(marks(shape, text.trimmed(), end + 1));
    }
    let (opener, closer) = Shape::brackets(own.text)?;
    let shape = Shape::with_marks(opener, closer)?;
    let inner = own.from(opener.len());
    let start = own.text.len() - inner.text.trim_start().len();
    let rest = &own.text[start..];
    let (text_end, end) = if rest.starts_with('"') {
        let text_end = start + quote_len(rest)?;
        let behind = own.text[text_end..].trim_start();
        let is_closed = behind.starts_with(closer);
        (text_end, is_closed.then(|| own.text.len() - behind.len())?)
    } else {
        let nested = (opener.len() == 1 && opener != ">").then_some(opener);
        let end = start + close(rest, nested, closer, quote_len)?;
        (end, end)
    };
    let text = own.part(start..text_end).trimmed();
    Some(marks(shape, text, end + closer.len()))
}

/// An opener without its closer: a rectangle from its first bracket to the bracket that fits.
fn loose_marks(own: Span<'_>) -> Result<Marks, Broken> {
    let (opener, closer) = match own.text.as_bytes().first() {
        Some(b'(') => ("(", ")"),
        Some(b'{') => ("{", "}"),
        Some(b'>') => (">", "]"),
        _ => ("[", "]"),
    };
    let nested = (opener != ">").then_some(opener);
    let end = 1 + close(&own.text[1..], nested, closer, quote_len).ok_or(Broken::Unclosed)?;
    let text = own.part(1..end).trimmed();
    Ok(Marks {
        range: own.part(0..end + 1).range(),
        shape: Shape::Loose,
        text: (!shown(text.text, Site::Marks).is_empty()).then(|| text.range()),
        shape_name: None,
        has_picture: false,
    })
}
