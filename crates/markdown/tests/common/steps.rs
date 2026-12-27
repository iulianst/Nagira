//! What is done to the boxes and arrows of a chart but for their texts, for property tests.

use nagira_markdown::flowchart::{Action, ArrowKind, Chart, Direction, Head, Line, Offered};
use proptest::prelude::*;
use proptest::sample::{Index, select};

/// What is done to the boxes and arrows of whatever chart is there.
#[derive(Clone, Debug)]
pub enum Step {
    Connect(Index, Index),
    NewFrom(Index),
    NewAlone,
    Delete(Index),
    Shape(Index, Offered),
    Kind(Index, ArrowKind),
    Direction(Direction),
}

impl Step {
    /// `None` if the chart has no part for it.
    pub fn action(&self, chart: &Chart) -> Option<Action> {
        let count = chart.boxes().len();
        let pick = |own: &Index| (count > 0).then(|| own.index(count) as u32);
        Some(match self {
            Self::Connect(from, to) => Action::Connect {
                from: pick(from)?,
                to: pick(to)?,
            },
            Self::NewFrom(from) => Action::NewFrom(pick(from)?),
            Self::NewAlone => Action::NewAlone,
            Self::Delete(own) => {
                let parts: Vec<_> = chart.parts().collect();
                Action::Delete(*parts.get(own.index(parts.len().max(1)))?)
            }
            Self::Shape(own, to) => Action::Shape(pick(own)?, *to),
            Self::Kind(own, kind) => {
                let count = chart.arrows().len();
                Action::Kind((count > 0).then(|| own.index(count) as u32)?, *kind)
            }
            Self::Direction(to) => Action::Direction(*to),
        })
    }
}

fn kind() -> impl Strategy<Value = ArrowKind> {
    let lines = vec![Line::Solid, Line::Dotted, Line::Thick];
    let heads = vec![
        (Head::None, Head::None),
        (Head::None, Head::Arrow),
        (Head::None, Head::Arrow),
        (Head::Arrow, Head::Arrow),
        (Head::None, Head::Round),
        (Head::Cross, Head::Cross),
    ];
    (select(lines), select(heads)).prop_map(|(line, (start, end))| ArrowKind { line, start, end })
}

fn direction() -> impl Strategy<Value = Direction> {
    select(vec![
        Direction::Down,
        Direction::Up,
        Direction::Right,
        Direction::Left,
    ])
}

pub fn steps() -> impl Strategy<Value = Vec<Step>> {
    let index = any::<Index>;
    let step = prop_oneof![
        3 => (index(), index()).prop_map(|(from, to)| Step::Connect(from, to)),
        3 => index().prop_map(Step::NewFrom),
        1 => Just(Step::NewAlone),
        4 => index().prop_map(Step::Delete),
        3 => (index(), select(&Offered::ALL[..])).prop_map(|(own, to)| Step::Shape(own, to)),
        3 => (index(), kind()).prop_map(|(own, kind)| Step::Kind(own, kind)),
        1 => direction().prop_map(Step::Direction),
    ];
    prop::collection::vec(step, 1..6)
}
