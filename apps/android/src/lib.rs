//! M1 spike 1 on Android: the same window, text and tap counter as the desktop spike, from the
//! pinned Rune commit. `rune android build` packages the library into an APK, and
//! `rune::android_main!` starts it inside Rune's `RuneActivity`.

#![forbid(unsafe_code)]

use rune::tok::{self, type_};
use rune::{App, AppSpec, Cx, El, col, el, text};

/// The app state. The spike only has a tap counter.
#[derive(Default)]
struct State {
    taps: u32,
}

/// The whole UI: a title, the tap counter, and a button that increments it.
fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(false);
    col()
        .w_full()
        .h_full()
        .center()
        .gap(16.0)
        .fill(t.bg)
        .child(text("Nagira").font(type_::TITLE).color(t.text))
        .child(text(format!("Taps: {}", s.taps)).color(t.text_secondary))
        .child(
            el().key("tap")
                .label("Tap")
                .focusable(true)
                .size(96.0, 40.0)
                .radius(8.0)
                .fill(t.card)
                .on_press(|s: &mut State| s.taps += 1)
                .child(text("Tap").color(t.text)),
        )
}

#[cfg(feature = "measure")]
const STRESS: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

pub fn start() {
    #[cfg(feature = "measure")]
    {
        let Ok(()) = nagira_ui::measure::run("stress-20k.md (bundled)", || {
            Ok::<_, std::convert::Infallible>(nagira_ui::State::new(nagira_render::items(
                &nagira_markdown::parse(STRESS),
            )))
        });
    }
    App::new(AppSpec::<State>::new(
        "Nagira",
        (360.0, 800.0),
        State::default,
        view,
    ))
    .run();
}

rune::android_main!(start);

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn tapping_the_button_increments_the_counter() {
        let env = Env {
            system_dark: true,
            scale: 3.0,
        };
        let mut rt = Runtime::new(State::default(), view, (360.0, 800.0), env);
        rt.frame(0.0);

        let (x, y) = rt.find("tap").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.taps, 1);
    }
}
