//! The app's settings: the theme mode, the accent colour, the language and whether images come from the web. They
//! are stored as plain text, one `key = value` line per setting. A missing file or a damaged line leaves the
//! defaults in place.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::{CoreError, save};

/// Which appearance the window uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    /// Follows the system's light or dark setting.
    #[default]
    Auto,
    Dark,
}

impl ThemeMode {
    /// Every mode, in the order the settings dialog lists them.
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Light, ThemeMode::Auto, ThemeMode::Dark];

    fn name(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Auto => "auto",
            ThemeMode::Dark => "dark",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }
}

/// The accent colour: the system's, or one of the named accents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    /// The accent the operating system reports.
    #[default]
    System,
    Blue,
    Purple,
    Pink,
    Orange,
    Green,
    Graphite,
}

impl Accent {
    /// Every choice, in the order the settings dialog lists them.
    pub const ALL: [Accent; 7] = [
        Accent::System,
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
        Accent::Orange,
        Accent::Green,
        Accent::Graphite,
    ];

    fn name(self) -> &'static str {
        match self {
            Accent::System => "system",
            Accent::Blue => "blue",
            Accent::Purple => "purple",
            Accent::Pink => "pink",
            Accent::Orange => "orange",
            Accent::Green => "green",
            Accent::Graphite => "graphite",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|accent| accent.name() == name)
    }
}

/// The values of a setting that is on or off.
const ON: &str = "on";
const OFF: &str = "off";

/// The value that makes the app follow the system's language.
const SYSTEM_LANGUAGE: &str = "system";

/// Every setting the app keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeMode,
    pub accent: Accent,
    /// The language tag the user picked, such as `fr-FR`. `None` follows the system's language.
    pub language: Option<String>,
    /// Whether the images of a document that are on the web are loaded from there.
    pub web_images: bool,
}

impl Settings {
    /// The text form: one `key = value` line per setting.
    #[must_use]
    pub fn to_text(&self) -> String {
        format!(
            "theme = {}\naccent = {}\nlanguage = {}\nweb-images = {}\n",
            self.theme.name(),
            self.accent.name(),
            self.language.as_deref().unwrap_or(SYSTEM_LANGUAGE),
            if self.web_images { ON } else { OFF }
        )
    }

    /// Reads the text form. Unknown keys and values are skipped, so a damaged file keeps the
    /// defaults for the settings it does not state correctly.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "theme" => settings.theme = ThemeMode::from_name(value).unwrap_or(settings.theme),
                "accent" => settings.accent = Accent::from_name(value).unwrap_or(settings.accent),
                "language" => match value {
                    "" => {}
                    SYSTEM_LANGUAGE => settings.language = None,
                    tag => settings.language = Some(tag.to_owned()),
                },
                // Anything else than `on` keeps the app off the web.
                "web-images" => settings.web_images = value == ON,
                _ => {}
            }
        }
        settings
    }
}

/// Reads the settings at `path`. A file that does not exist yet gives the defaults.
///
/// # Errors
///
/// Fails when the file exists but cannot be read.
pub fn load(path: &Path) -> Result<Settings, CoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Settings::from_text(&text)),
        Err(source) if source.kind() == ErrorKind::NotFound => Ok(Settings::default()),
        Err(source) => Err(CoreError::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Writes `settings` to `path`, creating its folder first if needed.
///
/// # Errors
///
/// Fails when the folder or the file cannot be written.
pub fn save(path: &Path, settings: &Settings) -> Result<(), CoreError> {
    save::own_file(path, &settings.to_text())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!("nagira-settings-{}-{name}", std::process::id()))
            .join("settings.txt")
    }

    #[test]
    fn the_text_form_reads_back_what_it_writes() {
        let settings = Settings {
            theme: ThemeMode::Dark,
            accent: Accent::Pink,
            language: Some("fr-FR".to_owned()),
            web_images: true,
        };
        assert_eq!(Settings::from_text(&settings.to_text()), settings);
        let system = Settings::default();
        assert_eq!(Settings::from_text(&system.to_text()), system);
    }

    #[test]
    fn the_language_is_a_tag_or_the_system() {
        assert_eq!(
            Settings::from_text("language = fr-FR\n")
                .language
                .as_deref(),
            Some("fr-FR")
        );
        assert_eq!(Settings::from_text("language = system\n").language, None);
        assert_eq!(Settings::from_text("language =\n").language, None);
    }

    #[test]
    fn web_images_are_off_unless_they_are_on() {
        assert!(!Settings::default().web_images);
        assert!(Settings::from_text("web-images = on\n").web_images);
        for value in ["off", "", "ON", "yes", "on off"] {
            let text = format!("web-images = on\nweb-images = {value}\n");
            assert!(!Settings::from_text(&text).web_images, "{value}");
        }
    }

    #[test]
    fn damaged_lines_keep_the_defaults() {
        let text = "theme = neon\naccent = pink\nno equals sign\n# comment\n";
        assert_eq!(
            Settings::from_text(text),
            Settings {
                theme: ThemeMode::Auto,
                accent: Accent::Pink,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn an_empty_file_gives_the_defaults() {
        assert_eq!(Settings::from_text(""), Settings::default());
    }

    #[test]
    fn a_missing_file_loads_the_defaults() {
        let path = temp_file("missing");
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
        assert_eq!(load(&path).expect("loads"), Settings::default());
    }

    #[test]
    fn saved_settings_load_back() {
        let path = temp_file("saved");
        let settings = Settings {
            theme: ThemeMode::Light,
            accent: Accent::Graphite,
            language: Some("es-ES".to_owned()),
            web_images: true,
        };
        save(&path, &settings).expect("saves");
        assert_eq!(load(&path).expect("loads"), settings);
    }
}
