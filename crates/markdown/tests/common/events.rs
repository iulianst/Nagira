//! What the Markdown parser itself reads in a document. The code under test has readers of its own, which can agree with
//! an edit that is wrong.

#![allow(dead_code, reason = "each test program uses only a part")]

use rune_markdown::{Event, Options, Parser, Tag, TagEnd};

const BLANK: &str = " ";

/// Stands for an image, which can be without any text.
const IMAGE: &str = "\u{fffc}";

/// What the parser reads, without where it is: the blocks, and each character with the marks around it, in any order of
/// these. A mark whose name starts as one of `left_out` is not there, such as `Strong`, `Code`, `Link` or `Html`.
/// Blanks in running text are as on a page: several are one, and at the ends of a block there are none.
pub fn events(text: &str, left_out: &[&str]) -> Vec<String> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut reader = Reader {
        left_out,
        events: Vec::new(),
        marks: Vec::new(),
        is_raw: false,
    };
    Parser::new_ext(text, options).for_each(|event| reader.read(event));
    reader.events
}

struct Reader<'a> {
    left_out: &'a [&'a str],
    events: Vec<String>,
    marks: Vec<String>,
    /// Whether it is in a block of code or HTML.
    is_raw: bool,
}

impl Reader<'_> {
    fn read(&mut self, event: Event<'_>) {
        match event {
            Event::Start(
                mark @ (Tag::Emphasis
                | Tag::Strong
                | Tag::Strikethrough
                | Tag::Link { .. }
                | Tag::Image { .. }),
            ) => {
                let is_image = matches!(mark, Tag::Image { .. });
                self.marks.push(format!("{mark:?}"));
                if is_image {
                    self.push(IMAGE);
                }
            }
            Event::End(
                TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image,
            ) => {
                self.marks.pop();
            }
            Event::Text(text) | Event::Html(text) => self.push(&text),
            Event::Code(text) => self.push_marked("Code", &text),
            Event::InlineHtml(text) => self.push_marked("Html", &text),
            Event::SoftBreak => self.push(BLANK),
            event => {
                if self.events.last().is_some_and(|last| last == BLANK) {
                    self.events.pop();
                }
                self.is_raw = matches!(event, Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock));
                self.events.push(format!("{event:?}"));
            }
        }
    }

    fn push_marked(&mut self, mark: &str, text: &str) {
        self.marks.push(mark.to_owned());
        self.push(text);
        self.marks.pop();
    }

    /// Adds the characters of `text`. No mark shows on a blank in running text, so it has none.
    fn push(&mut self, text: &str) {
        let is_kept = |mark: &&String| !self.left_out.iter().any(|name| mark.starts_with(name));
        let marks = self.marks.iter().filter(is_kept).map(String::as_str);
        let mut marks: Vec<_> = marks.collect();
        marks.sort_unstable();
        marks.dedup();
        let marks = marks.join(" ");
        for char in text.chars() {
            if self.is_raw || !char.is_whitespace() {
                self.events.push(format!("{char} {marks}"));
                continue;
            }
            // A character has a blank behind it, an event of a block has none.
            let is_behind_text = self
                .events
                .last()
                .is_some_and(|last| last.chars().nth(1) == Some(' '));
            if is_behind_text {
                self.events.push(BLANK.to_owned());
            }
        }
    }
}

/// Checks that the parser reads the same in `text` as in `wanted`, but for the marks that are `left_out`.
pub fn reads_as(text: &str, wanted: &str, left_out: &[&str]) -> Result<(), String> {
    let (is, was) = (events(text, left_out), events(wanted, left_out));
    if is == was {
        return Ok(());
    }
    let same = is
        .iter()
        .zip(&was)
        .take_while(|(is, was)| is == was)
        .count();
    let (is, was) = (is.get(same), was.get(same));
    Err(format!(
        "event {same} is {is:?}, not {was:?}, in\n{text:?}\n{wanted:?}"
    ))
}
