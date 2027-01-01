//! A flowchart in Mermaid's language, with the byte range of all that is found in it, so that an edit changes only the
//! bytes it has to.
//!
//! It is read as the engine that draws it does: each line alone, and a statement that is not understood is left out.
//! Mermaid itself reads on from line to line. Where the two would take a line for different things, the chart is
//! [`Unread::Open`] and is not edited.

mod build;
mod edit;
mod label;
mod lines;
mod open;
mod statement;

use nagira_core::ByteRange;

use build::Builder;
pub use edit::{Action, Changed, Offered, Refused, change, first_box};
use label::{Site, shown};
use statement::Statement;

/// What a chart may have. The engine's own limits, given by the one who draws.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// The most bytes of code.
    pub bytes: usize,
    /// The most bytes in a line of it.
    pub line: usize,
    /// The most boxes, arrows and subgraphs together.
    pub items: usize,
    /// The most subgraphs within each other.
    pub depth: usize,
}

/// Why a chart cannot be edited.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unread {
    /// The first word is not `graph` or `flowchart`.
    Other,
    /// Nothing but blank lines and comments.
    Empty,
    /// It is over one of the [`Limits`].
    TooLarge,
    /// This line, counted from 1, leaves something open for the next one.
    Open(u32),
}

/// A box or an arrow, by its number in the chart. In the order of [`Chart::parts`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ChartPart {
    /// A box, by its place in [`Chart::boxes`].
    Box(u32),
    /// An arrow, by its place in [`Chart::arrows`]. `linkStyle` counts them the same way.
    Arrow(u32),
}

/// What an arrow starts or ends at.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum End {
    /// A box, by its place in [`Chart::boxes`].
    Box(u32),
    /// A subgraph, by its place in [`Chart::subgraphs`].
    Subgraph(u32),
}

/// How an arrow is drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArrowKind {
    /// Its line.
    pub line: Line,
    /// The head at the box it comes from.
    pub start: Head,
    /// The head at the box it goes to.
    pub end: Head,
}

/// The line of an arrow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Line {
    /// `---`
    Solid,
    /// `-.-`
    Dotted,
    /// `===`
    Thick,
    /// `~~~`, which only holds its boxes together.
    Unseen,
}

/// The head of an arrow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Head {
    /// A line that just ends.
    None,
    /// `>` or `<`
    Arrow,
    /// `o`
    Round,
    /// `x`
    Cross,
}

/// Where a chart runs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    /// `TD` or `TB`
    Down,
    /// `BT`
    Up,
    /// `LR`
    Right,
    /// `RL`
    Left,
}

/// The shape of a box, told by the marks around its text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Shape {
    /// `[ ]`, and a box with its name alone.
    Rectangle,
    /// `( )`
    Rounded,
    /// `([ ])`
    Pill,
    /// `[[ ]]`
    Subroutine,
    /// `[( )]`
    Cylinder,
    /// `(( ))`
    Circle,
    /// `((( )))`
    DoubleCircle,
    /// `> ]`
    Flag,
    /// `{ }`
    Diamond,
    /// `{{ }}`
    Hexagon,
    /// `[/ /]`
    Slanted,
    /// `[\ \]`
    SlantedBack,
    /// `[/ \]`
    Trapezoid,
    /// `[\ /]`
    TrapezoidOnTop,
    /// An opener without its closer, as in `[/a]`. It is drawn as a rectangle that shows the other marks.
    Loose,
    /// `@{ shape: name }`, with the name in small letters. It is empty if there is none, for a rectangle.
    Named(String),
}

/// A box of a chart.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChartBox {
    /// Its name in the code.
    pub name: String,
    /// The text that it shows, with `\n` for a line break. That is its name if the code has no other.
    pub text: String,
    /// Its shape.
    pub shape: Shape,
    /// The innermost subgraph that it is in.
    pub subgraph: Option<u32>,
    /// Each place that names it.
    mentions: Vec<MentionAt>,
    /// The last of them with marks, which gives the shape.
    marks: Option<MentionAt>,
    /// The last of them with a text, and the text.
    text_at: Option<(MentionAt, ByteRange)>,
    /// Its name where it is first.
    name_at: ByteRange,
    /// It has an icon or a picture, which goes with another shape.
    has_picture: bool,
    /// It is the name of a subgraph that has no box, which arrows to it end at.
    is_subgraph: bool,
}

/// An arrow of a chart.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Arrow {
    /// Where it starts.
    pub from: End,
    /// Where it ends.
    pub to: End,
    /// Its text, with `\n` for a line break.
    pub text: Option<String>,
    /// How it is drawn.
    pub kind: ArrowKind,
    /// Its link in the code, which other arrows can share.
    link: LinkAt,
    /// Which boxes of the groups before and behind the link it joins.
    members: [u32; 2],
    /// Its text in the code, with its quotes, or else its marks.
    place: ByteRange,
}

/// A subgraph of a chart.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Subgraph {
    /// Its name in the code. Without one, no arrow can go to it.
    pub name: Option<String>,
    /// Its title in the code, with its quotes. Without brackets that is its name.
    pub title: ByteRange,
    /// The subgraph that it is in.
    pub parent: Option<u32>,
    /// That of its last `direction` line.
    direction: Option<Direction>,
    /// The statement that opens it.
    start: u32,
    /// Its `end`, if there is one.
    end: Option<u32>,
}

/// Where a box is named: the box `member` of the group `group` of a statement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MentionAt {
    statement: u32,
    group: u32,
    member: u32,
}

/// Where a link is: behind the group `link` of a statement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LinkAt {
    statement: u32,
    link: u32,
}

/// The first line of a chart.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Header {
    /// `graph` or `flowchart`.
    keyword: ByteRange,
    /// The word behind it, which should be a direction.
    direction: Option<ByteRange>,
}

/// A flowchart and where each part of it is in the code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Chart {
    header: Header,
    statements: Vec<Statement>,
    boxes: Vec<ChartBox>,
    arrows: Vec<Arrow>,
    subgraphs: Vec<Subgraph>,
    direction: Direction,
    unknown_lines: Vec<u32>,
}

/// Reads the flowchart `code`, which is the code of a block without its prefixes.
///
/// # Errors
///
/// Fails if it is no flowchart, over a limit, or not safe to edit.
pub fn read(code: &str, limits: &Limits) -> Result<Chart, Unread> {
    let is_too_long = |line: &str| line.len() > limits.line;
    // The length of all goes first, so that a huge text is not read.
    if code.len() > limits.bytes.min(u32::MAX as usize) || code.split(['\n', '\r']).any(is_too_long)
    {
        return Err(Unread::TooLarge);
    }
    let (mut lines, unclosed) = lines::body(code);
    let unclosed = unclosed.map(Unread::Open);
    let first = lines.next().ok_or(unclosed.unwrap_or(Unread::Empty))?;
    let (header, direction, rest) = lines::header(first.span).ok_or(Unread::Other)?;
    if let Some(unclosed) = unclosed {
        return Err(unclosed);
    }
    let mut builder = Builder::new(code, limits, direction);
    if header.direction.is_some() && direction.is_none() {
        builder.unknown(first.number);
    }
    let mut line = (first.number, rest);
    for next in lines {
        builder.line(line.0, line.1, next.span.text)?;
        line = (next.number, next.span);
    }
    builder.line(line.0, line.1, "")?;
    Ok(builder.finish(header))
}

/// Whether `code` begins as a flowchart does, also if [`read`] fails for it. Only as much of it as `limits` allow is looked at.
#[must_use]
pub fn is_flowchart(code: &str, limits: &Limits) -> bool {
    let start = &code[..code.floor_char_boundary(limits.bytes)];
    let first = lines::body(start).0.next();
    first.is_some_and(|line| lines::header(line.span).is_some())
}

impl Chart {
    /// All boxes, in the order in which the code names them.
    #[must_use]
    pub fn boxes(&self) -> &[ChartBox] {
        &self.boxes
    }

    /// All arrows, in the order of the code. A list such as `A & B --> C` has several.
    #[must_use]
    pub fn arrows(&self) -> &[Arrow] {
        &self.arrows
    }

    /// All subgraphs, in the order of the code.
    #[must_use]
    pub fn subgraphs(&self) -> &[Subgraph] {
        &self.subgraphs
    }

    /// As the engine draws it: that of the last `direction` line outside all subgraphs and before the first arrow, else
    /// that of the header.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// For each subgraph, the innermost one around its boxes, or itself, whose `direction` line counts, and that
    /// direction. `None` is the whole chart. As in Mermaid, the line does not count if an arrow goes from inside the
    /// subgraph to outside it. One that says the same as the chart counts too: the engine can turn the chart, and leaves
    /// the subgraph as it is.
    #[must_use]
    pub fn scopes(&self) -> Vec<(Option<u32>, Direction)> {
        let arrows: Vec<_> = self.arrows.iter().map(|arrow| self.homes(arrow)).collect();
        let mut scopes: Vec<(Option<u32>, Direction)> = Vec::new();
        // A subgraph comes after the one that it is in.
        for (number, own) in (0..).zip(&self.subgraphs) {
            let around = own.parent.and_then(|parent| scopes.get(parent as usize));
            let around = around.copied().unwrap_or((None, self.direction));
            let goes_out = |&[from, to]: &[Option<u32>; 2]| {
                self.is_within(from, number) != self.is_within(to, number)
            };
            scopes.push(match own.direction {
                Some(direction) if !arrows.iter().any(goes_out) => (Some(number), direction),
                _ => around,
            });
        }
        scopes
    }

    /// The innermost subgraph around the start of an arrow. The scope there is that of the whole arrow: the `direction` line
    /// of a subgraph does not count if an arrow goes out of it.
    #[must_use]
    pub fn home(&self, arrow: &Arrow) -> Option<u32> {
        self.homes(arrow)[0]
    }

    /// The innermost subgraph around each end of an arrow. An end at a subgraph is outside that one. But if the other end
    /// is in it, the engine draws the arrow to a box in it.
    fn homes(&self, arrow: &Arrow) -> [Option<u32>; 2] {
        let around = |end| match end {
            End::Box(own) => self.boxes.get(own as usize)?.subgraph,
            End::Subgraph(own) => Some(own),
        };
        let home = |end, other, is_first| match end {
            End::Subgraph(own) if !self.is_within(around(other), own) => self.parent(own),
            _ => self.drawn_end(end, is_first)?.subgraph,
        };
        [
            home(arrow.from, arrow.to, false),
            home(arrow.to, arrow.from, true),
        ]
    }

    /// The box that an arrow is drawn to: for a subgraph the first one in it, or the last one if the arrow starts there.
    #[must_use]
    pub fn drawn_end(&self, end: End, is_first: bool) -> Option<&ChartBox> {
        let subgraph = match end {
            End::Box(number) => return self.boxes.get(number as usize),
            End::Subgraph(number) => number,
        };
        let mut inner = self.boxes.iter();
        let is_in = |own: &&ChartBox| self.is_within(own.subgraph, subgraph);
        if is_first {
            inner.find(is_in)
        } else {
            inner.rfind(is_in)
        }
    }

    /// Whether the subgraph `own` is `number` or in it.
    fn is_within(&self, own: Option<u32>, number: u32) -> bool {
        std::iter::successors(own, |&own| self.parent(own)).any(|own| own == number)
    }

    fn parent(&self, subgraph: u32) -> Option<u32> {
        self.subgraphs.get(subgraph as usize)?.parent
    }

    /// The lines with something that is not understood, counted from 1.
    #[must_use]
    pub fn unknown_lines(&self) -> &[u32] {
        &self.unknown_lines
    }

    /// The parts that Tab goes through: all boxes, then the arrows that are drawn.
    pub fn parts(&self) -> impl Iterator<Item = ChartPart> + '_ {
        let boxes = (0..self.boxes.len() as u32).map(ChartPart::Box);
        let arrows = (0..)
            .zip(&self.arrows)
            .filter(|(_, arrow)| arrow.is_drawn());
        boxes.chain(arrows.map(|(number, _)| ChartPart::Arrow(number)))
    }

    /// Whether `part` can have a text. Not for start, stop and the like, nor for a box that is there for an empty
    /// subgraph.
    #[must_use]
    pub fn takes_text(&self, part: ChartPart) -> bool {
        match part {
            ChartPart::Box(number) => self
                .boxes
                .get(number as usize)
                .is_some_and(|own| !own.is_subgraph && own.shape.shows_text()),
            ChartPart::Arrow(number) => (number as usize) < self.arrows.len(),
        }
    }

    /// Whether the box with this number can have another shape. Not one with an icon or a picture, nor one that is
    /// there for an empty subgraph.
    #[must_use]
    pub fn takes_shape(&self, number: u32) -> bool {
        self.boxes
            .get(number as usize)
            .is_some_and(|own| !own.is_subgraph && !own.has_picture)
    }

    /// Where the text of the part is in the code, with its quotes. Without a text it is the name of the box or the
    /// marks of the arrow. It is empty for a part that is not there.
    #[must_use]
    pub fn place(&self, part: ChartPart) -> ByteRange {
        let place = match part {
            ChartPart::Box(number) => self
                .boxes
                .get(number as usize)
                .map(|own| own.text_at.map_or(own.name_at, |(_, range)| range)),
            ChartPart::Arrow(number) => self.arrows.get(number as usize).map(|own| own.place),
        };
        place.unwrap_or_default()
    }
}

impl Subgraph {
    /// The title that it shows, with `\n` for a line break. `code` is that of its chart.
    #[must_use]
    pub fn text(&self, code: &str) -> String {
        let title = &code[self.title.start as usize..self.title.end as usize];
        shown(title, Site::Marks)
    }
}

impl Arrow {
    /// Whether anything of it is drawn.
    fn is_drawn(&self) -> bool {
        self.kind.line != Line::Unseen || self.text.is_some()
    }
}

impl Direction {
    /// The direction that `word` stands for.
    fn named(word: &str) -> Option<Self> {
        match word {
            "TD" | "TB" => Some(Self::Down),
            "BT" => Some(Self::Up),
            "LR" => Some(Self::Right),
            "RL" => Some(Self::Left),
            _ => None,
        }
    }

    /// The word for it in the header.
    fn word(self) -> &'static str {
        match self {
            Self::Down => "TD",
            Self::Up => "BT",
            Self::Right => "LR",
            Self::Left => "RL",
        }
    }
}

/// The names of the shapes that are too small to show a text.
const WITHOUT_TEXT: [&str; 14] = [
    "sm-circ",
    "small-circle",
    "start",
    "f-circ",
    "filled-circle",
    "junction",
    "fr-circ",
    "framed-circle",
    "stop",
    "cross-circ",
    "crossed-circle",
    "summary",
    "fork",
    "join",
];

impl Shape {
    /// Each shape with brackets and its marks. Marks that begin with others come before these.
    const MARKS: [(Self, &str, &str); 14] = [
        (Self::DoubleCircle, "(((", ")))"),
        (Self::Pill, "([", "])"),
        (Self::Subroutine, "[[", "]]"),
        (Self::Cylinder, "[(", ")]"),
        (Self::Circle, "((", "))"),
        (Self::Hexagon, "{{", "}}"),
        (Self::Slanted, "[/", "/]"),
        (Self::Trapezoid, "[/", "\\]"),
        (Self::SlantedBack, "[\\", "\\]"),
        (Self::TrapezoidOnTop, "[\\", "/]"),
        (Self::Flag, ">", "]"),
        (Self::Rectangle, "[", "]"),
        (Self::Rounded, "(", ")"),
        (Self::Diamond, "{", "}"),
    ];

    /// The marks before and behind the text. Shapes without brackets have none.
    #[must_use]
    pub fn marks(&self) -> Option<(&'static str, &'static str)> {
        let own = Self::MARKS.iter().find(|(shape, ..)| shape == self);
        own.map(|&(_, open, close)| (open, close))
    }

    /// The marks that open and close the brackets which `text` begins with. Slanted ones are read as those of a rectangle.
    fn brackets(text: &str) -> Option<(&'static str, &'static str)> {
        let marks = Self::MARKS.iter().map(|&(_, open, close)| (open, close));
        let is_slanted = |open: &str| open.contains(['/', '\\']);
        marks
            .filter(|(open, _)| !is_slanted(open))
            .find(|(open, _)| text.starts_with(open))
    }

    /// The shape with these marks.
    fn with_marks(open: &str, close: &str) -> Option<Self> {
        let mut marks = Self::MARKS.iter();
        let own = marks.find(|own| (own.1, own.2) == (open, close));
        own.map(|(shape, ..)| shape.clone())
    }

    /// Where its text is.
    fn site(&self) -> Site {
        match self {
            Self::Named(_) => Site::Settings,
            _ => Site::Marks,
        }
    }

    fn shows_text(&self) -> bool {
        !matches!(self, Self::Named(name) if WITHOUT_TEXT.contains(&name.as_str()))
    }
}

#[cfg(test)]
mod tests;
