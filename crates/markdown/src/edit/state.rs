//! What the button of a command shows.

/// The state of a command for what is selected.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct State {
    /// Whether what is selected has what the command makes, so that the command takes it off.
    pub is_on: bool,
    /// Whether the command would change something.
    pub can_apply: bool,
}
