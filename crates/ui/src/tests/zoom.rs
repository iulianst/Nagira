use super::helpers::*;
use crate::zoom::*;
use crate::*;
use nagira_markdown::parse;
use rune::MagnifyEvent;
use rune::WheelEvent;
use rune::{Mods, Runtime};

#[test]
fn ctrl_wheel_magnification_zooms_all_text_in_five_percent_steps() {
    let mut rt = zoom_runtime();
    let base = sizes(&rt);
    for (size, _) in &base {
        assert!(*size == 13.0 || *size == 28.0, "base size {size}");
    }
    rt.magnify_event(
        MagnifyEvent::new(0.2)
            .at(200.0, 100.0)
            .wheel(true)
            .ticks(Some(1.0)),
    );
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.05);
    rt.magnify_event(
        MagnifyEvent::new(-1.0 / 6.0)
            .at(200.0, 100.0)
            .wheel(true)
            .ticks(Some(-1.0)),
    );
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.0);
    assert_eq!(rt.state.font_steps, 0);
}

#[test]
fn ctrl_wheel_events_zoom_when_they_arrive_as_plain_wheel() {
    let mut rt = zoom_runtime();
    let base = sizes(&rt);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    rt.wheel_event(
        WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
            .at(200.0, 100.0)
            .mods(ctrl)
            .precise(true),
    );
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.05);
    rt.wheel_event(
        WheelEvent::new(0.0, -WHEEL_NOTCH_POINTS)
            .at(200.0, 100.0)
            .mods(ctrl)
            .ticks(Some(-1.0)),
    );
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.0);

    let ctrl_alt = Mods {
        ctrl: true,
        alt: true,
        ..Mods::default()
    };
    rt.wheel_event(
        WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
            .at(200.0, 100.0)
            .mods(ctrl_alt)
            .precise(true),
    );
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.0);
}

#[test]
fn plain_wheel_scrolls_and_ctrl_wheel_anchors_the_viewport_center() {
    let markdown = format!(
        "{ZOOM_MARKDOWN}\n{}",
        (0..80)
            .map(|i| format!("line {i}\n\n"))
            .collect::<Vec<_>>()
            .concat()
    );
    let state = State::new(nagira_render::items(&parse(&markdown)));
    let mut rt = Runtime::new(state, view, (480.0, 240.0), env());
    rt.frame(0.0);
    settle(&mut rt);
    let (x, y) = rt.find("doc").expect("doc viewport");
    rt.pointer_move(x, y);
    // A plain wheel scrolls the document.
    let before = rt.state.scroll_y;
    rt.wheel_event(WheelEvent::new(0.0, -120.0).at(x, y).precise(true));
    settle(&mut rt);
    assert!(
        (rt.state.scroll_y - before).abs() > 1.0,
        "plain wheel should scroll: {before} -> {}",
        rt.state.scroll_y
    );
    // Ctrl+wheel zooms and keeps the viewport center anchored, so the text in the middle of
    // the screen stays put: the scroll offset grows by `r * scroll + (r - 1) * h / 2`.
    let scroll_before = rt.state.scroll_y;
    let viewport_h = rt.state.viewport_h;
    let before_zoom = sizes(&rt);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    rt.wheel_event(
        WheelEvent::new(0.0, WHEEL_NOTCH_POINTS)
            .at(x, y)
            .mods(ctrl)
            .precise(true),
    );
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &before_zoom, 1.05);
    let r = 1.0 + FONT_ZOOM_STEP;
    let expected = r * scroll_before + (r - 1.0) * viewport_h / 2.0;
    assert!(
        (rt.state.scroll_y - expected).abs() < 1.0,
        "Ctrl+wheel should anchor the viewport center: {} -> {} (expected {expected})",
        scroll_before,
        rt.state.scroll_y
    );
}

#[test]
fn pixel_precise_ctrl_scroll_accumulates_into_small_steps() {
    let mut rt = zoom_runtime();
    let base = sizes(&rt);
    let scroll = |rt: &mut Runtime<State>, delta: f32| {
        rt.magnify_event(MagnifyEvent::new(delta).at(200.0, 100.0).wheel(true));
    };
    for _ in 0..3 {
        scroll(&mut rt, 0.05);
    }
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.0);
    scroll(&mut rt, 0.05);
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.05);
    for _ in 0..4 {
        scroll(&mut rt, -0.05);
    }
    settle(&mut rt);
    assert_scaled(&sizes(&rt), &base, 1.0);
}

#[test]
fn font_zoom_clamps_to_its_limits() {
    let mut rt = zoom_runtime();
    let base = sizes(&rt);
    let notch = |rt: &mut Runtime<State>, ticks: f32| {
        rt.magnify_event(
            MagnifyEvent::new(0.2)
                .at(200.0, 100.0)
                .wheel(true)
                .ticks(Some(ticks)),
        );
    };
    notch(&mut rt, 100.0);
    settle(&mut rt);
    assert_eq!(rt.state.font_steps, MAX_FONT_ZOOM_STEPS);
    assert_scaled(&sizes(&rt), &base, 3.0);
    notch(&mut rt, -100.0);
    settle(&mut rt);
    assert_eq!(rt.state.font_steps, MIN_FONT_ZOOM_STEPS);
    assert_scaled(&sizes(&rt), &base, 0.5);
    notch(&mut rt, -MIN_FONT_ZOOM_STEPS as f32);
    settle(&mut rt);
    assert_eq!(rt.state.font_steps, 0);
    assert_scaled(&sizes(&rt), &base, 1.0);
}
