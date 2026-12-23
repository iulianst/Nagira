//! The app's language in the view: the words Rune draws in its own menus, and the names of the
//! settings choices. Every name comes from the localizer chosen at startup.

use std::sync::Arc;

use nagira_core::settings::{Accent, ThemeMode};
use nagira_i18n::{Localizer, Message};
use rune::Label;

/// Gives Rune's own labels, and its locale, the app's language. Rune keeps its English for the
/// labels [`rune_label`] does not name.
pub fn apply(localizer: &Arc<Localizer>) {
    let names = Arc::clone(localizer);
    rune::set_labels(move |label| rune_label(&names, label));
    rune::labels::set_locale(localizer.tag());
}

/// The app's text for one of Rune's labels, or `None` for a label Nagira does not name.
fn rune_label(localizer: &Localizer, label: Label<'_>) -> Option<String> {
    let message = match label {
        Label::Cut => Message::Cut,
        Label::Copy => Message::Copy,
        Label::Paste => Message::Paste,
        Label::SelectAll => Message::SelectAll,
        Label::Undo => Message::Undo,
        Label::Redo => Message::Redo,
        Label::Close => Message::Close,
        Label::Minimize => Message::Minimize,
        Label::Maximize => Message::Maximize,
        Label::Restore => Message::Restore,
        Label::ContextMenu => Message::ContextMenu,
        _ => return None,
    };
    Some(localizer.text(message))
}

/// The name of a theme choice in the settings dialog.
pub fn theme_name(localizer: &Localizer, mode: ThemeMode) -> String {
    let message = match mode {
        ThemeMode::Light => Message::ThemeLight,
        ThemeMode::Auto => Message::ThemeAuto,
        ThemeMode::Dark => Message::ThemeDark,
    };
    localizer.text(message)
}

/// The name of an accent in the settings dialog.
pub fn accent_name(localizer: &Localizer, accent: Accent) -> String {
    let message = match accent {
        Accent::System => Message::AccentSystem,
        Accent::Blue => Message::AccentBlue,
        Accent::Purple => Message::AccentPurple,
        Accent::Pink => Message::AccentPink,
        Accent::Orange => Message::AccentOrange,
        Accent::Green => Message::AccentGreen,
        Accent::Graphite => Message::AccentGraphite,
    };
    localizer.text(message)
}

/// The accessible label of an accent's swatch, such as "Blue accent".
pub fn accent_label(localizer: &Localizer, accent: Accent) -> String {
    localizer.text_with(
        Message::AccentLabel,
        &[("accent", &accent_name(localizer, accent))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labels_the_app_names_use_its_text() {
        let english = Localizer::for_locale(None);
        assert_eq!(
            rune_label(&english, Label::SelectAll).as_deref(),
            Some("Select All")
        );
        assert_eq!(rune_label(&english, Label::Close).as_deref(), Some("Close"));
        let french = Localizer::for_locale(Some("fr-FR"));
        assert_eq!(
            rune_label(&french, Label::ContextMenu).as_deref(),
            Some("Menu contextuel")
        );
    }

    #[test]
    fn the_labels_the_app_does_not_name_stay_rune_s() {
        let english = Localizer::for_locale(None);
        assert_eq!(rune_label(&english, Label::Spellcheck), None);
    }

    #[test]
    fn every_theme_and_accent_has_a_name() {
        let english = Localizer::for_locale(None);
        assert_eq!(theme_name(&english, ThemeMode::Auto), "Auto");
        assert_eq!(accent_name(&english, Accent::Graphite), "Graphite");
        assert_eq!(accent_label(&english, Accent::Blue), "Blue accent");
    }
}
