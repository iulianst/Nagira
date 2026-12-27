//! Charts that are not edited: Mermaid 11 cannot draw an arrow from an empty subgraph to itself.

use nagira_markdown::flowchart::{Chart, End};

/// Whether a subgraph has an arrow to itself. If it is empty, that is at a box with its name.
pub fn has_loop(chart: &Chart) -> bool {
    let is_subgraph = |name: &str| {
        let mut subgraphs = chart.subgraphs().iter();
        subgraphs.any(|own| own.name.as_deref() == Some(name))
    };
    let mut own = chart.arrows().iter().filter(|own| own.from == own.to);
    own.any(|own| match own.from {
        End::Subgraph(_) => true,
        End::Box(number) => is_subgraph(&chart.boxes()[number as usize].name),
    })
}
