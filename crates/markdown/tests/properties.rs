//! Properties of parsing that hold for any text.

use nagira_core::ByteRange;
use nagira_markdown::{Block, InlineKind, PIECE_BYTES, Piece, PieceKind, inlines, parse, split};
use proptest::prelude::*;
use rune_markdown::{Event, Options, Parser, Tag, TagEnd};

mod common;

/// Every block's range, outer blocks before the ones inside them.
fn ranges(blocks: &[Block<'_>], out: &mut Vec<ByteRange>) {
    for block in blocks {
        match block {
            Block::Heading { range, .. }
            | Block::Paragraph { range, .. }
            | Block::CodeBlock { range, .. }
            | Block::ThematicBreak { range }
            | Block::Table { range, .. } => out.push(*range),
            Block::Quote { range, blocks } => {
                out.push(*range);
                ranges(blocks, out);
            }
            Block::List { range, items, .. } => {
                out.push(*range);
                for item in items {
                    out.push(item.range);
                    ranges(&item.blocks, out);
                }
            }
        }
    }
}

/// Text made of pieces that open and close Markdown constructs.
fn markdown() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "a", "é", " ", "  ", "\n", "\r\n", "# ", "> ", "- ", "1. ", "```", "~~~", "`", "*", "**",
        "~", "[", "](x)", "!", "|", "---", "+++", "<div>", "</div>", "<b>", "\t", "\\",
    ]);
    prop::collection::vec(piece, 0..60).prop_map(|pieces| pieces.concat())
}

/// Lines that open, close or fill a fenced block, some after the marker of a quote or an item. None is
/// HTML, which `parse` gives an info string too.
fn fences() -> impl Strategy<Value = String> {
    let marker = prop::sample::select(vec!["", "", "", "> ", "> > ", "- ", "1. ", "  ", "\t"]);
    let line = prop::sample::select(vec![
        "```", "```", "~~~", "~~~~  ", "    ```", "x ```", "A", "    A", "text", "", "---", "a: b",
    ]);
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    let lines = prop::collection::vec((marker, line, ending), 1..=7);
    (lines, any::<bool>()).prop_map(|(lines, ends)| {
        let last = lines.len() - 1;
        let lines = lines.iter().enumerate();
        lines
            .flat_map(|(at, &(marker, line, ending))| {
                let ending = if at < last || ends { ending } else { "" };
                [marker, line, ending]
            })
            .collect()
    })
}

/// Whether each code block with an info string is closed, in order.
fn closed_in(blocks: &[Block<'_>], out: &mut Vec<bool>) {
    for block in blocks {
        match block {
            Block::CodeBlock {
                info: Some(_),
                closed,
                ..
            } => out.push(*closed),
            Block::Quote { blocks, .. } => closed_in(blocks, out),
            Block::List { items, .. } => {
                for item in items {
                    closed_in(&item.blocks, out);
                }
            }
            _ => {}
        }
    }
}

/// Checks that the pieces of `text` cover it in whole lines, each with its content inside.
fn check_pieces(text: &str) -> Result<(), String> {
    let pieces = split(text).pieces;
    if pieces.is_empty() {
        let blank = text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
        return if blank {
            Ok(())
        } else {
            Err("no pieces".into())
        };
    }
    let mut at = 0;
    for piece in &pieces {
        let fail = |what: &str| Err(format!("{what}: {piece:?} of {text:?}"));
        let (start, end) = (piece.range.start as usize, piece.range.end as usize);
        let content = piece.content;
        if start != at || end <= start {
            return fail("not in order");
        }
        let split_crlf = text[..start].ends_with('\r') && text[start..].starts_with('\n');
        if split_crlf || !(start == 0 || text[..start].ends_with(['\r', '\n'])) {
            return fail("not at a line");
        }
        if content.start < piece.range.start || content.end > piece.range.end {
            return fail("content outside");
        }
        let Some(content) = text.get(content.start as usize..content.end as usize) else {
            return fail("content inside a character");
        };
        let long = text.len() > PIECE_BYTES;
        if piece.kind == PieceKind::Source && !content.contains("]:") && !long {
            return fail("source without a definition");
        }
        at = end;
    }
    if at == text.len() {
        Ok(())
    } else {
        Err(format!("ends at {at} of {text:?}"))
    }
}

/// An inline construct as both ways of reading give it: what it is, with the text it shows, and its
/// range. Text next to text is one, and only breaks say where they start without where they end.
#[derive(Debug, PartialEq)]
enum Seen {
    Text(String),
    Break(&'static str, u32),
    Construct(String, ByteRange),
}

fn see_text(seen: &mut Vec<Seen>, text: &str) {
    let text = text.replace('\0', "\u{fffd}");
    if let Some(Seen::Text(last)) = seen.last_mut() {
        last.push_str(&text);
    } else {
        seen.push(Seen::Text(text));
    }
}

/// The inline constructs of a piece read alone.
fn seen_alone(text: &str, piece: &Piece, definitions: &nagira_markdown::Definitions) -> Vec<Seen> {
    let mut seen = Vec::new();
    let mut inside = 0;
    for inline in inlines(text, piece, definitions) {
        let range = inline.range;
        let name = match inline.kind {
            InlineKind::Text => {
                see_text(&mut seen, &text[range.start as usize..range.end as usize]);
                continue;
            }
            InlineKind::Character(shown) => {
                see_text(&mut seen, &shown);
                continue;
            }
            // The breaks in code and HTML have no event of their own.
            InlineKind::SoftBreak | InlineKind::HardBreak if range.start < inside => continue,
            InlineKind::SoftBreak => {
                seen.push(Seen::Break("soft", range.start));
                continue;
            }
            InlineKind::HardBreak => {
                seen.push(Seen::Break("hard", range.start));
                continue;
            }
            InlineKind::Html | InlineKind::Code { .. } => {
                inside = range.end;
                "leaf".into()
            }
            InlineKind::Emphasis => "emphasis".into(),
            InlineKind::Strong => "strong".into(),
            InlineKind::Strikethrough => "strike".into(),
            InlineKind::Link { dest } => format!("link {dest}"),
            InlineKind::Image { alt } => format!("image {alt}"),
            InlineKind::Math { tex, .. } => format!("math {tex}"),
        };
        seen.push(Seen::Construct(name, range));
    }
    seen
}

/// The inline constructs of each piece as the whole document gives them.
fn seen_whole(text: &str, pieces: &[Piece]) -> Vec<Vec<Seen>> {
    // The parser knows no front matter.
    let body = match pieces.first() {
        Some(first) if matches!(first.kind, PieceKind::Code(Some(_))) => {
            let front = text.starts_with("---") || text.starts_with("+++");
            if front { first.range.end as usize } else { 0 }
        }
        _ => 0,
    };
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut seen: Vec<Vec<Seen>> = pieces.iter().map(|_| Vec::new()).collect();
    let (mut blocks, mut images) = (0, 0);
    let mut image = (String::new(), ByteRange::default());
    for (event, range) in Parser::new_ext(&text[body..], options).into_offset_iter() {
        let range = ByteRange::new((range.start + body) as u32, (range.end + body) as u32);
        let at = pieces.partition_point(|piece| piece.range.end <= range.start);
        match &event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::Table(_)) => blocks += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock | TagEnd::Table) => blocks -= 1,
            _ => {}
        }
        if blocks > 0 {
            continue;
        }
        if images > 0 {
            match event {
                Event::Start(Tag::Image { .. }) => images += 1,
                Event::End(TagEnd::Image) => {
                    images -= 1;
                    if images == 0 {
                        let name = format!("image {}", image.0);
                        seen[at.min(pieces.len() - 1)].push(Seen::Construct(name, image.1));
                    }
                }
                Event::Text(shown) | Event::Code(shown) | Event::InlineHtml(shown) => {
                    image.0.push_str(&shown);
                }
                Event::SoftBreak => image.0.push(' '),
                Event::HardBreak => image.0.push('\n'),
                _ => {}
            }
            continue;
        }
        let name = match event {
            Event::Text(shown) => {
                see_text(&mut seen[at], &shown);
                continue;
            }
            Event::SoftBreak => {
                seen[at].push(Seen::Break("soft", range.start));
                continue;
            }
            Event::HardBreak => {
                // Spaces before the two that make it are no part of it.
                let own = &text[range.start as usize..range.end as usize];
                let spaces = own.len() - own.trim_start_matches(' ').len();
                let start = range.start + spaces.saturating_sub(2) as u32;
                seen[at].push(Seen::Break("hard", start));
                continue;
            }
            Event::Start(Tag::Image { .. }) => {
                images = 1;
                image = (String::new(), range);
                continue;
            }
            Event::Code(_) | Event::InlineHtml(_) => "leaf".into(),
            Event::Start(Tag::Emphasis) => "emphasis".into(),
            Event::Start(Tag::Strong) => "strong".into(),
            Event::Start(Tag::Strikethrough) => "strike".into(),
            Event::Start(Tag::Link { dest_url, .. }) => format!("link {dest_url}"),
            _ => continue,
        };
        seen[at].push(Seen::Construct(name, range));
    }
    seen
}

/// Checks that each piece of `text` reads alone as it does in the document.
fn check_inlines(text: &str) -> Result<(), String> {
    let split = split(text);
    let whole = seen_whole(text, &split.pieces);
    for (piece, whole) in split.pieces.iter().zip(whole) {
        // A paragraph over the limit has inline content, but does not show it.
        if piece.kind == PieceKind::Source && text.len() > PIECE_BYTES {
            continue;
        }
        let alone = seen_alone(text, piece, &split.definitions);
        // The parser knows no formula. The tests of formulas read those.
        let is_formula =
            |seen: &Seen| matches!(seen, Seen::Construct(name, _) if name.starts_with("math"));
        if alone.iter().any(is_formula) {
            continue;
        }
        if alone != whole {
            return Err(format!(
                "{piece:?}\nalone {alone:?}\nwhole {whole:?}\nof {text:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn a_piece_of_every_file_reads_alone_as_in_the_document() {
    for (name, text) in common::files() {
        check_inlines(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.2000}"));
    }
}

#[test]
fn the_pieces_of_every_file_cover_it() {
    for (name, text) in common::files() {
        check_pieces(&text).unwrap_or_else(|problem| panic!("{name}: {problem:.400}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn the_pieces_of_a_nested_document_cover_it(text in common::nested()) {
        prop_assert_eq!(check_pieces(&text), Ok(()));
    }

    #[test]
    fn a_piece_of_a_nested_document_reads_alone_as_in_it(text in common::nested()) {
        prop_assert_eq!(check_inlines(&text), Ok(()));
    }

    #[test]
    fn a_piece_of_any_text_reads_alone_as_in_it(text in markdown()) {
        prop_assert_eq!(check_inlines(&text), Ok(()));
    }

    #[test]
    fn the_pieces_of_any_text_cover_it(text in markdown()) {
        prop_assert_eq!(check_pieces(&text), Ok(()));
    }
}

proptest! {
    #[test]
    fn every_range_slices_the_text(text in markdown()) {
        let mut found = Vec::new();
        ranges(&parse(&text), &mut found);
        for range in found {
            let (start, end) = (range.start as usize, range.end as usize);
            prop_assert!(text.get(start..end).is_some(), "{range:?} of {text:?}");
        }
    }

    #[test]
    fn closed_agrees_with_the_splitter(text in fences()) {
        let mut parsed = Vec::new();
        closed_in(&parse(&text), &mut parsed);
        let pieces = split(&text).pieces;
        let split: Vec<bool> = pieces
            .iter()
            .filter_map(|piece| match piece.kind {
                PieceKind::Code(Some(fence)) => Some(fence.closed),
                _ => None,
            })
            .collect();
        prop_assert_eq!(parsed, split);
    }
}
