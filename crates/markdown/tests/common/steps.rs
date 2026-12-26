//! Boxes and arrows that are made in a chart, for property tests.

use nagira_markdown::flowchart::{Action, Chart};
use proptest::prelude::*;
use proptest::sample::Index;

/// What is done to the boxes and arrows of whatever chart is there.
#[derive(Clone, Debug)]
pub enum Step {
    Connect(Index, Index),
    NewFrom(Index),
    NewAlone,
    Delete(Index),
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
        })
    }
}

pub fn steps() -> impl Strategy<Value = Vec<Step>> {
    let index = any::<Index>;
    let step = prop_oneof![
        3 => (index(), index()).prop_map(|(from, to)| Step::Connect(from, to)),
        3 => index().prop_map(Step::NewFrom),
        1 => Just(Step::NewAlone),
        4 => index().prop_map(Step::Delete),
    ];
    prop::collection::vec(step, 1..6)
}
