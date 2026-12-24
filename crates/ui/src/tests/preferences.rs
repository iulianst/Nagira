use super::helpers::*;
use crate::preferences::*;
use crate::*;
use nagira_core::settings::Accent;
use nagira_core::settings::ThemeMode;
use rune::Runtime;
use rune::tok::{self};
use std::fs;

#[test]
fn the_theme_choice_picks_dark_unless_light_or_dark_is_forced() {
    assert!(!is_dark(ThemeMode::Light, true));
    assert!(is_dark(ThemeMode::Dark, false));
    assert!(is_dark(ThemeMode::Auto, true));
    assert!(!is_dark(ThemeMode::Auto, false));
}

#[test]
fn the_system_accent_is_the_system_color_and_named_accents_are_rune_s() {
    let system = rune::Color::srgb(0x12_34_56);
    assert_eq!(accent_color(Accent::System, true, system), system);
    assert_eq!(
        accent_color(Accent::Blue, true, system),
        tok::accent(0, true)
    );
    assert_ne!(
        accent_color(Accent::Blue, true, system),
        accent_color(Accent::Pink, true, system)
    );
    assert_ne!(
        accent_color(Accent::Blue, true, system),
        accent_color(Accent::Blue, false, system)
    );
}

#[test]
fn the_gear_opens_the_settings_dialog_and_its_button_closes_it() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
    rt.frame(0.0);
    assert!(rt.find("settings-dialog").is_none());
    click(&mut rt, "settings-button");
    assert!(rt.find("settings-dialog").is_some(), "the gear opens it");
    click(&mut rt, "settings-close");
    assert!(rt.find("settings-dialog").is_none(), "its button closes it");
}

#[test]
fn a_theme_choice_applies_at_once_and_is_saved() {
    let dir = std::env::temp_dir().join(format!("nagira-ui-settings-{}", std::process::id()));
    let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
    rt.state.config_dir = Some(dir.clone());
    rt.frame(0.0);
    click(&mut rt, "settings-button");
    click(&mut rt, "theme-Dark");
    assert_eq!(rt.state.settings.theme, ThemeMode::Dark);
    assert_eq!(
        settings::load(&dir.join(SETTINGS_FILE))
            .expect("settings load")
            .theme,
        ThemeMode::Dark
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_accent_choice_is_kept_in_the_settings() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
    rt.frame(0.0);
    click(&mut rt, "settings-button");
    click(&mut rt, "accent-Pink");
    assert_eq!(rt.state.settings.accent, Accent::Pink);
    click(&mut rt, "accent-System");
    assert_eq!(rt.state.settings.accent, Accent::System);
}

#[test]
fn the_language_picker_lists_the_system_and_each_shipped_language() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
    rt.frame(0.0);
    click(&mut rt, "settings-button");
    assert!(rt.find("language-system").is_some());
    for language in nagira_i18n::languages() {
        let key = format!("language-{}", language.tag);
        assert!(rt.find(&key).is_some(), "{key} is in the picker");
        assert!(has_text(&rt, language.name), "{} is named", language.name);
    }
}

#[test]
fn picking_a_language_changes_the_text_and_is_saved() {
    let dir = config_folder("picked-language");
    let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
    rt.state.config_dir = Some(dir.clone());
    rt.frame(0.0);
    click(&mut rt, "settings-button");
    click(&mut rt, "language-fr-FR");
    assert_eq!(rt.state.localizer.tag(), "fr-FR");
    assert!(has_text(&rt, "Paramètres"), "the dialog is in French");
    assert_eq!(
        settings::load(&dir.join(SETTINGS_FILE))
            .expect("settings load")
            .language
            .as_deref(),
        Some("fr-FR")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn system_default_follows_the_system_again() {
    let dir = config_folder("system-language");
    let mut rt = Runtime::new(State::default(), view, (900.0, 700.0), env());
    rt.state.config_dir = Some(dir.clone());
    rt.state.system_tag = Some("fr-CA".to_owned());
    rt.frame(0.0);
    click(&mut rt, "settings-button");
    click(&mut rt, "language-es-ES");
    assert_eq!(rt.state.localizer.tag(), "es-ES");
    click(&mut rt, "language-system");
    assert_eq!(rt.state.localizer.tag(), "fr-FR");
    assert_eq!(rt.state.settings.language, None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_saved_language_wins_over_the_system_language_at_start() {
    let config = config_folder("saved-language");
    let saved = Settings {
        language: Some("es-ES".to_owned()),
        ..Settings::default()
    };
    settings::save(&config.join(SETTINGS_FILE), &saved).expect("saves");
    let s = startup(None, Some(&config), Some("fr-FR"));
    assert_eq!(s.localizer.tag(), "es-ES");
    let _ = fs::remove_dir_all(&config);
}

#[test]
fn the_system_language_is_used_when_none_is_saved() {
    let s = startup(None, None, Some("fr-CA"));
    assert_eq!(s.localizer.tag(), "fr-FR");
    let s = startup(None, None, None);
    assert_eq!(s.localizer.tag(), "en-US");
}

#[test]
fn the_settings_dialog_scrolls_in_a_low_window() {
    let mut rt = Runtime::new(State::default(), view, (900.0, 400.0), env());
    settle(&mut rt);
    click(&mut rt, "settings-button");
    settle(&mut rt);
    let rect = |rt: &Runtime<State>, key: &str| {
        let elements = rt.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.expect("it is there").rect
    };
    let [_, top, _, height] = rect(&rt, "settings-dialog");
    assert!(top >= 0.0 && top + height <= 400.0, "{top} {height}");
    let before = rect(&rt, "web-images-on")[1];
    rt.wheel(450.0, 200.0, -3000.0);
    settle(&mut rt);
    let [_, top, _, height] = rect(&rt, "web-images-on");
    assert!(top < before && top + height <= 400.0, "{before} {top}");
}
