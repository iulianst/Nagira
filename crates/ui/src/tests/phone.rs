//! What a phone app uses: a document that is not a file, and the screen's safe area.

use super::helpers::*;
use crate::*;
use rune::Runtime;

#[test]
fn a_bundled_document_is_shown_without_a_file_or_a_panel() {
    let mut rt = Runtime::new(
        State::preview("# Title\n\nbody\n", None),
        view,
        (360.0, 700.0),
        env(),
    );
    rt.frame(0.0);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Title"))
    );
    assert!(rt.find("panel").is_none(), "the file panel starts closed");
    assert_eq!(rt.state.shown_path(), None);
}

#[test]
fn the_view_keeps_clear_of_the_safe_area() {
    let mut rt = Runtime::new(state_of("body\n"), view, (360.0, 700.0), env());
    rt.frame(0.0);
    let (x, y) = rt.find("settings-button").expect("the toolbar is shown");

    rt.set_safe_area([40.0, 30.0, 20.0, 0.0]);
    // Rune eases the move to the new inset.
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    let (inset_x, inset_y) = rt.find("settings-button").expect("the toolbar is shown");
    assert!((inset_y - y - 40.0).abs() < 0.5, "{y} moved to {inset_y}");
    assert!((x - inset_x - 30.0).abs() < 0.5, "{x} moved to {inset_x}");
}
