//! M3 stage 0 trial: what the earlier spikes did not cover before live-preview editing is built.
//! `wrapped` shows a paragraph written over several lines as one. `page` has one writable field and
//! read-only ones around it, and keeps a composition going while the page changes.

#![forbid(unsafe_code)]

pub mod page;
pub mod wrapped;
