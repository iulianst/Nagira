//! The theme, accent and language the user picked, applied and saved.

use std::sync::Arc;

use crate::io::Job;
use crate::language;
use crate::{SETTINGS_FILE, State, window_title};
use nagira_core::settings::{Accent, ThemeMode};
use nagira_i18n::Localizer;
use rune::Tx;
use rune::tok::{self};

/// Applies a theme choice and saves it.
pub(crate) fn set_theme(s: &mut State, mode: ThemeMode) {
    s.settings.theme = mode;
    save_settings(s);
}

/// Applies an accent choice and saves it.
pub(crate) fn set_accent(s: &mut State, accent: Accent) {
    s.settings.accent = accent;
    save_settings(s);
}

/// Makes the picked language the app's text, or the system's when none is picked. Rune's own menu
/// words follow it.
pub(crate) fn use_language(s: &mut State) {
    let tag = s.settings.language.as_deref().or(s.system_tag.as_deref());
    s.localizer = Arc::new(Localizer::for_locale(tag));
    language::apply(&s.localizer);
}

/// Picks the app's language, or the system's with `None`. The text and the window title change at
/// once, and the choice is saved.
pub(crate) fn set_language(s: &mut State, tx: &mut Tx, language: Option<String>) {
    s.settings.language = language;
    use_language(s);
    tx.set_title(window_title(s));
    save_settings(s);
}

/// Saves the settings when there is a config folder. A failed save is reported; the choice still
/// applies for this run.
pub(crate) fn save_settings(s: &mut State) {
    let Some(dir) = &s.config_dir else {
        return;
    };
    if s.keep_settings_file {
        return;
    }
    let job = Job::Settings {
        path: dir.join(SETTINGS_FILE),
        settings: s.settings.clone(),
    };
    s.store(job);
}

/// Whether the window draws its dark theme: the chosen mode, or the system's setting for auto.
pub(crate) fn is_dark(mode: ThemeMode, system_dark: bool) -> bool {
    match mode {
        ThemeMode::Light => false,
        ThemeMode::Auto => system_dark,
        ThemeMode::Dark => true,
    }
}

/// The accent color for `accent`: the system's accent, or Rune's named accent for the appearance.
pub(crate) fn accent_color(accent: Accent, dark: bool, system: rune::Color) -> rune::Color {
    match accent {
        Accent::System => system,
        Accent::Blue => tok::accent(0, dark),
        Accent::Purple => tok::accent(1, dark),
        Accent::Pink => tok::accent(2, dark),
        Accent::Orange => tok::accent(3, dark),
        Accent::Green => tok::accent(4, dark),
        Accent::Graphite => tok::accent(5, dark),
    }
}
