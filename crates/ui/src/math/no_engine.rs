//! Stands in for the engine in a build without the feature `math`.

use super::{Bitmap, Look};

/// Draws nothing.
pub(super) fn draw(_tex: &str, _is_display: bool, _look: Look) -> Result<Bitmap, String> {
    Err("this build has no math".to_owned())
}
