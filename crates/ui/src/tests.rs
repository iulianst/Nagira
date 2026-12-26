//! Headless tests of the view.

pub(crate) mod acts;
mod files;
#[path = "../../core/tests/common/folder.rs"]
pub(crate) mod folder;
pub(crate) mod helpers;
#[cfg(feature = "math")]
mod math;
mod panel;
mod phone;
mod popup;
mod preferences;
mod reload;
mod render;
mod selection;
mod tables;
mod thumb;
mod zoom;
