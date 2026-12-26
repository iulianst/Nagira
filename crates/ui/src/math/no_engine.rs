//! Stands in for the engine in a build without the feature `math`.

use nagira_markdown::tex::Tex;

use super::{Bitmap, Look, Places};

/// Draws nothing.
pub(super) fn draw(_tex: &str, _is_display: bool, _look: Look) -> Result<Bitmap, String> {
    Err("this build has no math".to_owned())
}

/// Draws nothing.
#[expect(dead_code, reason = "an open formula asks for it")]
pub(super) fn draw_open(
    tex: &str,
    _read: Option<&Tex>,
    is_display: bool,
    look: Look,
) -> Result<(Bitmap, Option<Places>), String> {
    draw(tex, is_display, look).map(|bitmap| (bitmap, None))
}
