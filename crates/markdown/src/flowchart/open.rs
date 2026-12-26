//! What a line leaves open for the next one.
//!
//! The engine reads each line alone, and Mermaid reads on. So a text over two lines is one text for Mermaid, while the
//! engine can take its second line for a box. An edit there would change the text of something else, or a new line would
//! land in the middle of a text. Such charts are not edited.
//!
//! So each statement has to be whole: in a form that Mermaid reads to its end as the engine does, or one that Mermaid
//! refuses for sure, and with it the chart. All else counts as open.
//!
//! One difference is not told, since the engine draws what the writer meant: Mermaid always takes an `o` or `x` that
//! touches the dashes for a head. In `A---oB` that is the first letter of a box here, and in `A -- no--> B` the last one
//! of a text.

use super::Shape;
use super::lines::{Span, close, keyword};

/// Whether something in `line` is not whole. The engine cuts it into `statements`, and `next` is the text of the next
/// line. `is_in_tag` says whether the line begins in a tag. What only the engine leaves open shows when a statement is
/// read.
pub(super) fn is_open(
    line: Span<'_>,
    statements: &[Span<'_>],
    next: &str,
    is_in_tag: bool,
) -> bool {
    // The line itself can begin with one behind the header.
    let mut pieces = line.text.split(';').map(str::trim_start);
    if pieces.any(is_open_comment) {
        return true;
    }
    let Some((last, others)) = statements.split_last() else {
        return false;
    };
    is_lost_to_direction(line.text.trim_start(), others.is_empty(), next)
        || has_open_tag(line, statements, is_in_tag)
        || COLOR_WORDS
            .iter()
            .any(|word| loses_its_end(&line.text[..last.start - line.start], word))
        || !is_whole(last.text)
        || others.iter().any(|own| {
            // For Mermaid, the `;` can belong to a color, a text for screen readers or a sign.
            let word = keyword(own.text);
            matches!(word, "style" | "classDef" | "accTitle" | "accDescr")
                || ends_with_code(own.text)
                || !is_whole(own.text)
        })
}

/// Whether `text`, behind a `;`, is a comment for the engine and not whole for Mermaid, to which the `%%` is a box.
fn is_open_comment(text: &str) -> bool {
    text.strip_prefix("%%").is_some_and(|text| {
        let behind = text.trim_start_matches(is_letter);
        let rest = behind.trim_start();
        !rest.is_empty() && (rest.len() == behind.len() || !is_refused_behind_box(rest))
    })
}

/// Whether Mermaid can read the quotes in `line` in another way. In a tag it makes each `="a"` a `='a'`. So nothing that
/// ends a text or a box is between such quotes, and no `;` that ends the statement, which has only the first of them
/// then. `is_in` says whether the line begins in a tag.
fn has_open_tag(line: Span<'_>, statements: &[Span<'_>], mut is_in: bool) -> bool {
    let mut at = 0;
    statements.iter().any(|own| {
        let start = own.start - line.start;
        own.text.match_indices("=\"").any(|(sign, marks)| {
            is_in = is_in_tag(&line.text[at..start + sign], is_in);
            at = start + sign;
            let value = &own.text[sign + marks.len()..];
            let end = value.find(['"', '>']);
            is_in
                && end.is_none_or(|end| {
                    let (value, end) = value.split_at(end);
                    let mut marks = ["--", "==", "-.", ".-", "~~~"].iter();
                    // Else the tag ends first, and the `"` is one of the text.
                    end.starts_with('"')
                        && (value.contains(['[', ']', '(', ')', '{', '}', '|'])
                            || marks.any(|marks| value.contains(marks)))
                })
        })
    })
}

/// Whether a tag such as `<b` has no `>` at the end of `text`. It can be over many lines, and `is_in` says whether one is
/// open before.
pub(super) fn is_in_tag(text: &str, is_in: bool) -> bool {
    let is_name = |char: char| char.is_ascii_alphanumeric() || char == '_';
    let signs = text.match_indices(['<', '>']);
    signs.fold(is_in, |is_in, (at, sign)| {
        sign == "<" && (is_in || text[at + 1..].starts_with(is_name))
    })
}

/// The words that Mermaid looks for colors behind, one after the other.
pub(super) const COLOR_WORDS: [&str; 2] = ["style", "classDef"];

/// Whether Mermaid takes the `;` behind `text`, the last one of a line, away when it looks for colors behind `word`. It does
/// so in names and texts too, if there is a `:` later with a `#` in the same word.
pub(super) fn loses_its_end(text: &str, word: &str) -> bool {
    let behind = text.split_once(word).map_or("", |(_, behind)| behind);
    let mut values = behind.split(':').skip(1);
    values.any(|value| {
        let first = value.split(char::is_whitespace).next();
        first.is_some_and(|first| first.contains('#'))
    })
}

/// Whether Mermaid takes a line with more in it for a `direction` line. It does so wherever these words are, in a text
/// too, and skips the rest of the line. The second word can be in the next line.
fn is_lost_to_direction(line: &str, is_alone: bool, next: &str) -> bool {
    const WORD: &str = "direction";
    // Mermaid reads what is behind these in other ways.
    if is_alone && matches!(keyword(line), "click" | "accTitle" | "accDescr") {
        return false;
    }
    let is_named = |text: &str| {
        let mut names = ["TB", "TD", "BT", "RL", "LR"].iter();
        names.any(|name| text.starts_with(name))
    };
    line.match_indices(WORD).any(|(at, _)| {
        let rest = &line[at + WORD.len()..];
        let named = rest.trim_start();
        if named.is_empty() {
            is_named(next)
        } else {
            // At the start of a line, it is what it looks like.
            let is_own = is_alone && at == 0;
            named.len() < rest.len() && is_named(named) && !is_own
        }
    })
}

/// Whether nothing of the statement is open.
fn is_whole(statement: &str) -> bool {
    // Mermaid reads a new statement right behind an `end`.
    if let Some(rest) = statement.strip_prefix("end")
        && !rest.starts_with(|char: char| char.is_ascii_alphanumeric() || char == '_')
    {
        let rest = rest.trim_start();
        return rest.is_empty() || rest.starts_with("%%") && !is_open_comment(rest);
    }
    let word = keyword(statement);
    let behind = &statement[word.len()..];
    let rest = behind.trim_start();
    let is_apart = rest.len() < behind.len();
    match word {
        // The text goes to the end of the line, whatever is in it.
        "accTitle" => is_filled(rest),
        "accDescr" => {
            let is_closed = || rest.split_once('}').is_some_and(|(_, end)| end.is_empty());
            is_filled(rest) || is_apart && rest.starts_with('{') && is_closed()
        }
        // Mermaid has no `title`. It refuses a box with a word behind it.
        "title" => is_apart && is_refused_behind_box(rest) && rest.starts_with(is_letter),
        "direction" => is_apart && word_len(rest) == Some(rest.len()),
        "subgraph" => behind.is_empty() || is_apart && is_title(rest),
        "style" | "classDef" | "class" | "linkStyle" => {
            is_apart && !rest.is_empty() && are_texts_closed(rest)
        }
        "click" => is_apart && is_click(rest),
        _ => is_chain(statement),
    }
}

/// Whether there is a `:` with something behind it.
fn is_filled(text: &str) -> bool {
    text.strip_prefix(':')
        .is_some_and(|value| !value.trim().is_empty())
}

/// Whether the title of a subgraph ends with its line. Mermaid reads on behind the words `end` and `click`.
fn is_title(text: &str) -> bool {
    let start = text.find(['[', '"']).unwrap_or(text.len());
    let (words, marks) = text.split_at(start);
    let has_click = || {
        let mut words = words.split_whitespace();
        words.any(|word| ends_with_word(word, "click"))
    };
    let reads_on = marks.is_empty() && ends_with_word(words, "end") || has_click();
    !reads_on && are_texts_closed(text)
}

/// Whether `word` is at the end of `text`, and for Mermaid no part of a longer name.
fn ends_with_word(text: &str, word: &str) -> bool {
    text.strip_suffix(word).is_some_and(|before| {
        // A number at the start is a word of its own.
        let before = before.trim_end_matches(|char: char| char.is_ascii_digit());
        let is_joined = |char: char| {
            char.is_ascii_alphabetic() || matches!(char, '_' | '-' | '.' | '/' | '\'' | '+')
        };
        !before.ends_with(is_joined)
    })
}

/// Whether Mermaid takes the end of `name` for a word of its own if a blank or the end of the line is behind it. With
/// marks right behind it, it is a name.
pub(super) fn needs_marks(name: &str) -> bool {
    ["call", "click", "href"]
        .iter()
        .any(|word| ends_with_word(name, word))
}

/// Whether a box with a link has it, and not in the next line.
fn is_click(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().take(3).collect();
    let is_named = |name: &str| word_len(name) == Some(name.len());
    match words[..] {
        [] | [_] | [_, "href"] => false,
        // What is between the brackets goes to the first `)`, also in quotes.
        [name, "call", ..] => {
            let behind = text
                .split_once('(')
                .and_then(|(_, own)| own.split_once(')'));
            is_named(name) && behind.is_some_and(|(_, rest)| are_texts_closed(rest))
        }
        [name, ..] => is_named(name) && are_texts_closed(text),
    }
}

/// Whether each quote and bracket has its other one, and no `;` is there but that of a sign. Empty quotes are nothing for
/// Mermaid, so a word before them can take the end of the line along.
fn are_texts_closed(text: &str) -> bool {
    let mut at = 0;
    while let Some(char) = text[at..].chars().next() {
        let len = match char {
            ';' if !ends_with_code(&text[..at]) => None,
            '"' if !has_empty_quotes(&text[at..]) => quote_len(&text[at..]),
            '"' => None,
            '[' | '(' | '{' => bracket_len(&text[at..]),
            _ => Some(char.len_utf8()),
        };
        let Some(len) = len else { return false };
        at += len;
    }
    true
}

/// Whether a `#` and a word are at the end, which are a sign with the `;` behind them.
fn ends_with_code(text: &str) -> bool {
    let before = text.trim_end_matches(|char: char| char.is_ascii_alphanumeric() || char == '_');
    before.len() < text.len() && before.ends_with('#')
}

/// Whether `text` is boxes with an arrow or a `&` between them, or something that Mermaid refuses.
fn is_chain(text: &str) -> bool {
    // An arrow at the start joins what the line before ends with. Its head is no box.
    if begins_with_arrow(text) {
        return false;
    }
    let mut rest = text;
    loop {
        let Some(len) = box_len(rest) else {
            return false;
        };
        let behind = &rest[len..];
        rest = behind.trim_start();
        if rest.is_empty() {
            return true;
        }
        if let Some(next) = rest.strip_prefix('&') {
            rest = next.trim_start();
            continue;
        }
        let is_apart = rest.len() < behind.len();
        let before = &text[..text.len() - behind.len()];
        // Mermaid takes `call ()` and `accDescr { }` for nothing, also where a box can be.
        if rest.starts_with('(') && before.ends_with("call")
            || rest.starts_with('{') && before.ends_with("accDescr")
        {
            return false;
        }
        if is_apart && is_refused_behind_box(rest) {
            return true;
        }
        // Dots that touch a name are a part of it.
        let is_in_name = !is_apart && rest.starts_with('.') && before.ends_with(is_letter);
        let Some(len) = arrow_len(rest).filter(|_| !is_in_name) else {
            return false;
        };
        rest = rest[len..].trim_start();
    }
}

/// Whether Mermaid refuses `text` behind a box and a space. There can only be an arrow, which can have a name, or a `&`.
/// Empty quotes, `call ()` and `accDescr { }` are nothing for it, so it reads on behind them.
fn is_refused_behind_box(text: &str) -> bool {
    let word = text.split_whitespace().next().unwrap_or_default();
    let has_name = word.chars().skip(1).any(|char| char == '@');
    let is_nothing = has_empty_quotes(text) || word == "call" || word.starts_with("accDescr");
    !text.starts_with('&') && !begins_with_arrow(text) && !has_name && !is_nothing
}

fn is_letter(char: char) -> bool {
    char.is_alphanumeric() || char == '_'
}

/// How long the name is that `text` begins with: letters, and single signs between them that begin nothing else.
fn word_len(text: &str) -> Option<usize> {
    let mut len = 0;
    loop {
        let rest = &text[len..];
        let sign = usize::from(len > 0 && rest.starts_with(['-', '.', '/', ',', ':', '\'', '+']));
        let Some(letter) = rest[sign..].chars().next().filter(|&char| is_letter(char)) else {
            break;
        };
        len += sign + letter.len_utf8();
    }
    (len > 0).then_some(len)
}

/// How long the box is that `text` begins with, with its marks and its class.
fn box_len(text: &str) -> Option<usize> {
    let name = word_len(text)?;
    let rest = &text[name..];
    let marks = match rest.chars().next() {
        // The engine takes it for a box.
        Some('{') if text[..name].ends_with("accDescr") => return None,
        Some('[' | '(' | '{') => bracket_len(rest)?,
        Some('>') => text_len(rest, "]")?,
        Some('@') if rest.starts_with("@{") => settings_len(rest)?,
        _ => 0,
    };
    let len = name + marks;
    match text[len..].strip_prefix(":::") {
        Some(class) => Some(len + ":::".len() + word_len(class)?),
        None => Some(len),
    }
}

/// How long `@{ }` is. Mermaid reads it as YAML, so there are only words with a plain or a quoted text.
fn settings_len(text: &str) -> Option<usize> {
    let end = 1 + text_len(&text[1..], "}")?;
    let mut rest = &text["@{".len()..end - 1];
    while !rest.trim().is_empty() {
        let comma = close(rest, None, ",", plain_quote_len).unwrap_or(rest.len());
        let (name, value) = rest[..comma].split_once(':')?;
        let is_name = name.trim().chars().all(|char| char.is_ascii_alphabetic());
        let text = value.trim();
        let is_plain = text.starts_with(|char| is_letter(char) || char == '/')
            && !text.contains(['"', '[', ']', '{', '}'])
            && !text.contains(" #")
            && !text.contains(": ");
        let is_quoted = text.starts_with('"') && plain_quote_len(text) == Some(text.len());
        if !is_name || !value.starts_with(char::is_whitespace) || !(is_plain || is_quoted) {
            return None;
        }
        rest = rest.get(comma + 1..).unwrap_or_default();
    }
    Some(end)
}

/// Whether an arrow is at the start, with or without a head.
fn begins_with_arrow(text: &str) -> bool {
    let is_arrow = |text: &str| {
        let dots = text.trim_start_matches('.');
        let is_dotted_end = dots.len() < text.len() && dots.starts_with('-');
        let mut marks = ["--", "==", "-.", "~~~"].iter();
        is_dotted_end || marks.any(|marks| text.starts_with(marks))
    };
    is_arrow(text) || text.strip_prefix(['<', 'o', 'x']).is_some_and(is_arrow)
}

/// How long the arrow is that `text` begins with, with its name and its texts.
fn arrow_len(text: &str) -> Option<usize> {
    let name = word_len(text).filter(|&len| text[len..].starts_with('@'));
    let start = name.map_or(0, |len| len + 1);
    let start = start + usize::from(text[start..].starts_with(['<', 'o', 'x']));
    let run = run_len(&text[start..]);
    let marks = &text[start..start + run];
    let head = head_len(&text[start + run..]);
    let mut end = start + run + head;
    if head == 0 && matches!(marks, "--" | "==" | "-.") {
        let closer = if marks == "-." { ".-" } else { marks };
        let inner = &text[end..];
        let len = close(inner, None, closer, quote_len)?;
        // A mark that touches the arrow is a part of it for only one of the two.
        if inner.starts_with('>') || inner[..len].ends_with(['-', '=', '.', '~', '<']) {
            return None;
        }
        let run = run_len(&inner[len..]);
        if !is_arrow_run(&inner[len..len + run], 2) {
            return None;
        }
        end += len + run + head_len(&inner[len + run..]);
    } else if !is_arrow_run(marks, 3 - head) {
        return None;
    }
    let behind = text[end..].trim_start();
    if behind.starts_with('|') {
        end = text.len() - behind.len() + text_len(behind, "|")?;
    }
    Some(end)
}

/// How many marks of arrows `text` begins with.
fn run_len(text: &str) -> usize {
    text.len() - text.trim_start_matches(['-', '=', '.', '~']).len()
}

/// How long the head is that `text` begins with. An `o` or `x` before a letter is the start of a name or a text.
fn head_len(text: &str) -> usize {
    let is_head = text.starts_with('>')
        || text.strip_prefix(['o', 'x']).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(|char: char| char.is_whitespace() || char == '|')
        });
    usize::from(is_head)
}

/// Whether these marks are an arrow, with `least` of them if they are all the same.
fn is_arrow_run(marks: &str, least: usize) -> bool {
    let all = |mark: char| marks.trim_start_matches(mark).is_empty();
    let dots = marks.strip_prefix('-').unwrap_or(marks);
    let dots = dots.strip_suffix('-').unwrap_or_default();
    let is_dotted = !dots.is_empty() && dots.trim_start_matches('.').is_empty();
    is_dotted
        || (all('-') || all('=')) && marks.len() >= least
        || all('~') && marks.len() >= "~~~".len()
}

/// How long the text with its marks is. They are one sign before it, and `closer` behind it.
fn text_len(text: &str, closer: &str) -> Option<usize> {
    let quote = if closer == "}" {
        plain_quote_len
    } else {
        quote_len
    };
    Some(1 + close(&text[1..], None, closer, quote)? + closer.len())
}

/// How long the brackets are that `text` begins with, with what is in them.
fn bracket_len(text: &str) -> Option<usize> {
    // Mermaid has two more shapes, which the engine takes for texts.
    if text.starts_with("(-") || text.starts_with("[|") {
        return None;
    }
    let (opener, closer) = Shape::brackets(text)?;
    let nested = (opener.len() == 1).then_some(opener);
    let text = &text[opener.len()..];
    Some(opener.len() + close(text, nested, closer, quote_len)? + closer.len())
}

/// How long the quoted text is, for Mermaid. A `\` is a sign like others, and `` "` `` ends with `` `" `` alone.
fn quote_len(text: &str) -> Option<usize> {
    match text.strip_prefix("\"`") {
        Some(rest) => Some(2 + rest.find("`\"")? + 2),
        None => plain_quote_len(text),
    }
}

/// Whether `text` begins with quotes that have nothing in them.
fn has_empty_quotes(text: &str) -> bool {
    text.starts_with("\"\"") || text.starts_with("\"``\"")
}

fn plain_quote_len(text: &str) -> Option<usize> {
    Some(1 + text[1..].find('"')? + 1)
}
