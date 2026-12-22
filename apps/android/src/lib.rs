//! Nagira on Android: the viewer in Rune's `RuneActivity`, started by `rune::android_main!`.
//! `rune android build` packages the library into an APK.
//!
//! Until a document is picked, the app shows the stress document bundled into it.

#![forbid(unsafe_code)]

use nagira_ui::State;
use rune::{App, AppSpec, CpuFirst};

/// The document shown until one is picked: large, so scrolling is tried on the hard case.
const DOCUMENT: &str = include_str!("../../../tests/fixtures/stress/stress-20k.md");

/// The app's state factory.
fn init() -> State {
    State::preview(DOCUMENT, nagira_i18n::system_locale().as_deref())
}

pub fn start() {
    #[cfg(feature = "measure")]
    {
        let Ok(()) = nagira_ui::measure::run("stress-20k.md (bundled)", || {
            Ok::<_, std::convert::Infallible>(State::new(nagira_render::items(
                &nagira_markdown::parse(DOCUMENT),
            )))
        });
    }
    // Rune uses the GPU, except where setting it up is known to crash.
    let rendering = if nagira_platform::gpu_crashes() {
        CpuFirst::Only
    } else {
        CpuFirst::Auto
    };
    // `setup` and `poll` read a picked document off the UI thread.
    App::new(AppSpec {
        setup: Some(nagira_ui::setup),
        poll: Some(nagira_ui::poll),
        ..AppSpec::new("Nagira", (360.0, 800.0), init, nagira_ui::view)
    })
    .cpu_first(rendering)
    .run();
}

rune::android_main!(start);

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn the_app_opens_on_the_bundled_document() {
        let env = Env {
            system_dark: true,
            scale: 3.0,
        };
        let mut rt = Runtime::new(init(), nagira_ui::view, (360.0, 700.0), env);
        rt.frame(0.0);

        let title = DOCUMENT
            .lines()
            .next()
            .unwrap()
            .trim_start_matches(['#', ' ']);
        assert!(
            rt.elements()
                .iter()
                .any(|element| element.text.as_deref() == Some(title)),
            "the first heading is on screen"
        );
    }
}
