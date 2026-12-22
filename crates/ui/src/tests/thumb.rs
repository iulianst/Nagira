use super::helpers::*;
use crate::zoom::*;

#[test]
fn a_thumb_has_no_length_without_a_scroll_range() {
    assert_eq!(thumb_geometry(0.0, 0.0, 500.0), (0.0, 0.0));
    assert_eq!(thumb_geometry(0.0, 100.0, 0.0), (0.0, 0.0));
}

#[test]
fn the_thumb_is_the_viewport_share_and_follows_the_offset() {
    assert_eq!(thumb_geometry(0.0, 500.0, 500.0), (0.0, 250.0));
    assert_eq!(thumb_geometry(250.0, 500.0, 500.0), (125.0, 250.0));
    assert_eq!(thumb_geometry(500.0, 500.0, 500.0), (250.0, 250.0));
}

#[test]
fn the_thumb_keeps_a_minimum_length_and_stays_in_the_track() {
    let (top, len) = thumb_geometry(1_000_000.0, 1_000_000.0, 100.0);
    assert_eq!(len, SCROLL_THUMB_MIN);
    assert_eq!(top, 100.0 - SCROLL_THUMB_MIN);
}

#[test]
fn the_thumb_shows_only_when_the_document_scrolls() {
    let (short, _) = copying_runtime(TWO_PARAGRAPHS);
    assert_eq!(thumb_rect(&short)[3], 0.0);
    let (long, _) = copying_runtime(&long_document(200));
    assert!(thumb_rect(&long)[3] > 0.0);
}

#[test]
fn dragging_the_thumb_scrolls_the_document() {
    let (mut rt, _board) = copying_runtime(&long_document(200));
    let before = rt.state.scroll_y;
    let (x, y) = centre(thumb_rect(&rt));
    drag(&mut rt, (x, y), (x, y + 100.0));
    assert!(
        rt.state.scroll_y > before + 1.0,
        "{before} -> {}",
        rt.state.scroll_y
    );
}
