//! The shape of a box: other marks around its text, or another name in `@{ }`.

use nagira_core::ByteRange;

use super::faults::with_single_quotes;
use super::text::{Old, is_quoted, written};
use super::wanted::Meaning;
use super::{CodeChange, Made, Plan, Refused, add_setting, line_break, old_at, slice, with_marks};
use crate::flowchart::label::{Site, shown};
use crate::flowchart::statement::Marks;
use crate::flowchart::{Chart, ChartBox, ChartPart, Shape};

/// The shapes that the editor offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Offered {
    /// `[ ]`
    Rectangle,
    /// `( )`
    Rounded,
    /// `([ ])`
    Pill,
    /// `{ }`
    Diamond,
    /// `(( ))`
    Circle,
    /// `{{ }}`
    Hexagon,
    /// `[( )]`
    Cylinder,
    /// `[/ /]`
    Slanted,
}

/// The names of each shape in `@{ }`. The first one is written.
const NAMES: [(Offered, &[&str]); 8] = [
    (
        Offered::Rectangle,
        &["rect", "rectangle", "proc", "process", ""],
    ),
    (Offered::Rounded, &["rounded", "event"]),
    (Offered::Pill, &["stadium", "pill", "terminal"]),
    (
        Offered::Diamond,
        &["diam", "diamond", "decision", "question"],
    ),
    (Offered::Circle, &["circle", "circ"]),
    (Offered::Hexagon, &["hex", "hexagon", "prepare"]),
    (Offered::Cylinder, &["cyl", "cylinder", "database", "db"]),
    (Offered::Slanted, &["lean-r", "lean-right", "in-out"]),
];

impl Offered {
    /// All of them, in the order of the list in the app.
    pub const ALL: [Self; 8] = [
        Self::Rectangle,
        Self::Rounded,
        Self::Pill,
        Self::Diamond,
        Self::Circle,
        Self::Hexagon,
        Self::Cylinder,
        Self::Slanted,
    ];

    /// The one that `shape` is drawn as. `None` if it is not among them.
    #[must_use]
    pub fn of(shape: &Shape) -> Option<Self> {
        match shape {
            Shape::Named(name) => {
                let mut names = NAMES.iter();
                let own = names.find(|(_, names)| names.contains(&name.as_str()));
                own.map(|own| own.0)
            }
            Shape::Loose => Some(Self::Rectangle),
            shape => Self::ALL.into_iter().find(|own| own.shape() == *shape),
        }
    }

    /// Its shape with brackets.
    fn shape(self) -> Shape {
        match self {
            Self::Rectangle => Shape::Rectangle,
            Self::Rounded => Shape::Rounded,
            Self::Pill => Shape::Pill,
            Self::Diamond => Shape::Diamond,
            Self::Circle => Shape::Circle,
            Self::Hexagon => Shape::Hexagon,
            Self::Cylinder => Shape::Cylinder,
            Self::Slanted => Shape::Slanted,
        }
    }

    /// The name that Mermaid has for it in `@{ }`.
    fn name(self) -> &'static str {
        let own = NAMES.iter().find(|own| own.0 == self);
        own.map_or("", |(_, names)| names[0])
    }

    /// Whether `inner`, all that is between the brackets of another shape without quotes, means the same between those of this
    /// one. Each sign and each two were tried at both ends and in the middle, in Mermaid 10.9.8, 11.12.2 and 12.2.0.
    fn fits(self, inner: &str) -> bool {
        let is_other_mark = match self {
            Self::Rectangle => inner.starts_with(['/', '\\']),
            Self::Rounded | Self::Circle => inner.starts_with('-'),
            // Behind a `/` or `\` that is no mark, Mermaid takes them for an arrow.
            Self::Slanted => inner.ends_with('/') || inner.contains("~~~"),
            Self::Pill | Self::Diamond | Self::Hexagon | Self::Cylinder => false,
        };
        let has_marks = inner.contains(['"', '|', '(', ')', '[', ']', '{', '}']);
        !is_other_mark && !has_marks && !inner.trim().is_empty()
    }
}

/// How the box `number` gets the shape `to`. `None` if it has it already.
pub(super) fn plan<'a>(
    code: &str,
    chart: &'a Chart,
    number: u32,
    to: Offered,
    before: Meaning<'a>,
) -> Result<Option<Plan<'a>>, Refused> {
    let own = chart.boxes.get(number as usize);
    let own = own.filter(|_| chart.takes_shape(number));
    let own = own.ok_or(Refused::Unwritable)?;
    if Offered::of(&own.shape) == Some(to) {
        return Ok(None);
    }
    let (ways, shape) = with_shape(code, chart, own, to).ok_or(Refused::Unwritable)?;
    Ok(Some(Plan {
        ways,
        wanted: before.with_shape(number, shape),
        made: Made::Part(ChartPart::Box(number)),
    }))
}

/// The ways to give the box `own` the shape `to`, and that shape as it is written there.
pub(super) fn with_shape(
    code: &str,
    chart: &Chart,
    own: &ChartBox,
    to: Offered,
) -> Option<(Vec<Vec<CodeChange>>, Shape)> {
    let shape = to.shape();
    let (open, close) = shape.marks()?;
    let Some(at) = own.marks else {
        let mention = chart.mention(*own.mentions.first()?)?;
        let texts = written(&own.name, Old::default(), Site::Marks, "");
        let way = |text| with_marks(code, mention, &format!("{open}{text}{close}"));
        return Some((texts.into_iter().map(way).collect(), shape));
    };
    let marks = chart.mention(at)?.marks.as_ref()?;
    if let Shape::Named(_) = marks.shape {
        let change = named(code, marks, to.name())?;
        return Some((vec![vec![change]], Shape::Named(to.name().to_owned())));
    }
    let mut ways = Vec::new();
    if let Some((old_open, old_close)) = marks.shape.marks() {
        let [start, end] = [marks.range.start, marks.range.end];
        let [from, to_end] = [start + old_open.len() as u32, end - old_close.len() as u32];
        let quoted = marks.text.filter(|text| is_quoted(slice(code, *text)));
        let inner = slice(code, ByteRange::new(from, to_end));
        if quoted.is_some() || to.fits(&with_single_quotes(inner)) {
            // Mermaid refuses a blank before a quote mark, but for one in slanted marks. Quotes with nothing in them are
            // nothing for it, so the blank beside them is the text, and it needs one.
            let is_empty = |text| matches!(slice(code, text), "\"\"" | "\"``\"");
            let from = match quoted {
                Some(text) if to != Offered::Slanted && !is_empty(text) => text.start,
                _ => from,
            };
            let change = |start, end, text: &str| CodeChange {
                range: ByteRange::new(start, end),
                text: text.to_owned(),
            };
            ways.push(vec![change(start, from, open), change(to_end, end, close)]);
        }
    }
    if ways.is_empty() {
        let (old, text) = match marks.text {
            Some(text) => {
                // A quote mark in brackets that do not fit is a sign of the text.
                let old = match marks.shape {
                    Shape::Loose => Old {
                        source: slice(code, text),
                        ..Old::default()
                    },
                    _ => old_at(code, text),
                };
                (old, shown(slice(code, text), Site::Marks))
            }
            None => (Old::default(), own.text.clone()),
        };
        let texts = written(
            text.trim_end(),
            old,
            Site::Marks,
            line_break(old.source, code),
        );
        let quoted = texts.into_iter().filter(|text| is_quoted(text));
        let way = |text| {
            vec![CodeChange {
                range: marks.range,
                text: format!("{open}{text}{close}"),
            }]
        };
        ways.extend(quoted.map(way));
    }
    Some((ways, shape))
}

/// Writes `name` as the shape in `@{ }`. Quotes around the one that was there stay.
fn named(code: &str, marks: &Marks, name: &str) -> Option<CodeChange> {
    let Some(mut range) = marks.shape_name else {
        return add_setting(code, marks, &format!("shape: {name}"));
    };
    let old = slice(code, range);
    if old.len() > 1 && old.starts_with(['"', '\'']) && old.ends_with(['"', '\'']) {
        range.start += 1;
        range.end -= 1;
    }
    Some(CodeChange {
        range,
        text: name.to_owned(),
    })
}
