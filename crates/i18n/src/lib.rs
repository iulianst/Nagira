//! Nagira's messages in the user's language. Every text the user reads is a [`Message`], formatted
//! from a Fluent catalog compiled into the binary. The system language picks the catalog, and a
//! language with no catalog shows English.

#![forbid(unsafe_code)]

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentError, FluentResource};

/// A text the user reads. Each catalog gives the message its text under [`Message::id`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    Save,
    Discard,
    Overwrite,
    ReloadFromDisk,
    Cancel,
    UnsavedQuestion,
    ChangedQuestion,
    ReadMode,
    SourceMode,
    EditMode,
    ModeButton,
    WindowTitle,
    Settings,
    CloseSettings,
    Theme,
    Accent,
    ThemeLight,
    ThemeAuto,
    ThemeDark,
    AccentSystem,
    AccentBlue,
    AccentPurple,
    AccentPink,
    AccentOrange,
    AccentGreen,
    AccentGraphite,
    AccentLabel,
    HideFilePanel,
    ShowFilePanel,
    OpenFile,
    UnsavedChanges,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Undo,
    Redo,
    Close,
    Minimize,
    Maximize,
    Restore,
}

impl Message {
    /// Every message, for checks that cover the whole catalog.
    pub const ALL: [Self; 41] = [
        Self::Save,
        Self::Discard,
        Self::Overwrite,
        Self::ReloadFromDisk,
        Self::Cancel,
        Self::UnsavedQuestion,
        Self::ChangedQuestion,
        Self::ReadMode,
        Self::SourceMode,
        Self::EditMode,
        Self::ModeButton,
        Self::WindowTitle,
        Self::Settings,
        Self::CloseSettings,
        Self::Theme,
        Self::Accent,
        Self::ThemeLight,
        Self::ThemeAuto,
        Self::ThemeDark,
        Self::AccentSystem,
        Self::AccentBlue,
        Self::AccentPurple,
        Self::AccentPink,
        Self::AccentOrange,
        Self::AccentGreen,
        Self::AccentGraphite,
        Self::AccentLabel,
        Self::HideFilePanel,
        Self::ShowFilePanel,
        Self::OpenFile,
        Self::UnsavedChanges,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::SelectAll,
        Self::Undo,
        Self::Redo,
        Self::Close,
        Self::Minimize,
        Self::Maximize,
        Self::Restore,
    ];

    /// The message's id in the catalogs.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::Discard => "discard",
            Self::Overwrite => "overwrite",
            Self::ReloadFromDisk => "reload-from-disk",
            Self::Cancel => "cancel",
            Self::UnsavedQuestion => "unsaved-question",
            Self::ChangedQuestion => "changed-question",
            Self::ReadMode => "mode-read",
            Self::SourceMode => "mode-source",
            Self::EditMode => "mode-edit",
            Self::ModeButton => "mode-button",
            Self::WindowTitle => "window-title",
            Self::Settings => "settings",
            Self::CloseSettings => "close-settings",
            Self::Theme => "theme",
            Self::Accent => "accent",
            Self::ThemeLight => "theme-light",
            Self::ThemeAuto => "theme-auto",
            Self::ThemeDark => "theme-dark",
            Self::AccentSystem => "accent-system",
            Self::AccentBlue => "accent-blue",
            Self::AccentPurple => "accent-purple",
            Self::AccentPink => "accent-pink",
            Self::AccentOrange => "accent-orange",
            Self::AccentGreen => "accent-green",
            Self::AccentGraphite => "accent-graphite",
            Self::AccentLabel => "accent-label",
            Self::HideFilePanel => "hide-file-panel",
            Self::ShowFilePanel => "show-file-panel",
            Self::OpenFile => "open-file",
            Self::UnsavedChanges => "unsaved-changes",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::SelectAll => "select-all",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Close => "close",
            Self::Minimize => "minimize",
            Self::Maximize => "maximize",
            Self::Restore => "restore",
        }
    }
}

/// A language the app ships a catalog for. The name is the language's own, as a picker shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language {
    /// The BCP 47 tag, such as `en`.
    pub tag: &'static str,
    /// The language's name in that language, such as `Deutsch`.
    pub name: &'static str,
}

/// A language's catalog: its tag and name, and its Fluent source compiled into the binary.
struct Catalog {
    tag: &'static str,
    name: &'static str,
    source: &'static str,
}

/// The source catalog. Every other catalog must define the same messages.
const ENGLISH: Catalog = Catalog {
    tag: "en",
    name: "English",
    source: include_str!("../locales/en.ftl"),
};

/// The catalogs the app ships with.
const CATALOGS: &[Catalog] = &[ENGLISH];

/// Every language the app ships a catalog for, in the order of the catalogs, for a language picker.
pub fn languages() -> impl Iterator<Item = Language> {
    CATALOGS.iter().map(|catalog| Language {
        tag: catalog.tag,
        name: catalog.name,
    })
}

/// The catalog for the language `tag` (BCP 47, such as `de-DE`): the first one whose language
/// matches its primary subtag, else `fallback`.
fn pick<'a>(catalogs: &'a [Catalog], fallback: &'a Catalog, tag: Option<&str>) -> &'a Catalog {
    let language = tag
        .and_then(|tag| tag.split(['-', '_']).next())
        .unwrap_or_default();
    catalogs
        .iter()
        .find(|catalog| catalog.tag.eq_ignore_ascii_case(language))
        .unwrap_or(fallback)
}

/// The messages in one language, ready to format.
pub struct Localizer {
    tag: &'static str,
    bundle: FluentBundle<FluentResource>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer").field("tag", &self.tag).finish()
    }
}

impl Localizer {
    /// The messages for the language `tag`, or English when no catalog matches or `tag` is `None`.
    pub fn for_locale(tag: Option<&str>) -> Self {
        Self::from_catalog(pick(CATALOGS, &ENGLISH, tag))
    }

    /// The messages for the system's language, read once at startup.
    pub fn for_system() -> Self {
        Self::for_locale(sys_locale::get_locale().as_deref())
    }

    /// The tag of the language in use, such as `en`.
    pub fn tag(&self) -> &'static str {
        self.tag
    }

    /// The message's text.
    pub fn text(&self, message: Message) -> String {
        self.text_with(message, &[])
    }

    /// The message's text, with `args` filling its placeholders by name.
    pub fn text_with(&self, message: Message, args: &[(&str, &str)]) -> String {
        self.format(message, args).0
    }

    fn from_catalog(catalog: &Catalog) -> Self {
        let language = catalog.tag.parse().unwrap_or_default();
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        // Labels carry no invisible bidi marks, so a message's text is exactly its catalog text.
        bundle.set_use_isolating(false);
        let resource = match FluentResource::try_new(catalog.source.to_owned()) {
            Ok(resource) => resource,
            // A broken catalog still gives its readable messages. The tests reject it.
            Err((resource, _)) => resource,
        };
        // Duplicate ids are rejected by the tests, so a failed add needs no handling here.
        let _ = bundle.add_resource(resource);
        Self {
            tag: catalog.tag,
            bundle,
        }
    }

    /// The formatted text, and any formatting errors. A missing placeholder still gives readable
    /// text, so the errors are for the tests.
    fn format(&self, message: Message, args: &[(&str, &str)]) -> (String, Vec<FluentError>) {
        let Some(pattern) = self
            .bundle
            .get_message(message.id())
            .and_then(|found| found.value())
        else {
            // A message the catalog lacks shows its id, so the gap is visible. The tests reject it.
            return (message.id().to_owned(), Vec::new());
        };
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            fluent_args.set(*name, *value);
        }
        let mut errors = Vec::new();
        let text = self
            .bundle
            .format_pattern(pattern, Some(&fluent_args), &mut errors);
        (text.into_owned(), errors)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Arguments for every placeholder the catalogs use, so each message can be formatted.
    const ARGS: [(&str, &str); 4] = [
        ("name", "notes.md"),
        ("path", "/notes/notes.md"),
        ("mode", "Read"),
        ("accent", "Blue"),
    ];

    /// A second catalog, to show that a language is picked and read like the English one.
    const GERMAN: Catalog = Catalog {
        tag: "de",
        name: "Deutsch",
        source: "save = Speichern\n",
    };

    #[test]
    fn every_catalog_defines_every_message() {
        for catalog in CATALOGS {
            let localizer = Localizer::from_catalog(catalog);
            for message in Message::ALL {
                assert!(
                    localizer
                        .bundle
                        .get_message(message.id())
                        .and_then(|found| found.value())
                        .is_some(),
                    "{} has no text for {message:?}",
                    catalog.tag
                );
            }
        }
    }

    #[test]
    fn every_message_formats_without_errors() {
        for catalog in CATALOGS {
            let localizer = Localizer::from_catalog(catalog);
            for message in Message::ALL {
                let (_, errors) = localizer.format(message, &ARGS);
                assert!(errors.is_empty(), "{} {message:?}: {errors:?}", catalog.tag);
            }
        }
    }

    #[test]
    fn message_ids_are_unique() {
        let ids: HashSet<&str> = Message::ALL.into_iter().map(Message::id).collect();
        assert_eq!(ids.len(), Message::ALL.len());
    }

    #[test]
    fn english_text_is_exactly_the_catalog_text() {
        let english = Localizer::for_locale(None);
        assert_eq!(english.text(Message::Save), "Save");
        assert_eq!(
            english.text_with(Message::UnsavedQuestion, &[("name", "notes.md")]),
            "Save the changes to notes.md?"
        );
    }

    #[test]
    fn a_language_without_a_catalog_shows_english() {
        assert_eq!(Localizer::for_locale(Some("fr-FR")).tag(), "en");
        assert_eq!(Localizer::for_locale(None).tag(), "en");
    }

    #[test]
    fn the_catalog_matches_the_primary_language_subtag() {
        let catalogs = [GERMAN];
        for tag in ["de", "de-DE", "de_AT", "DE-ch"] {
            assert_eq!(pick(&catalogs, &ENGLISH, Some(tag)).tag, "de", "{tag}");
        }
        assert_eq!(pick(&catalogs, &ENGLISH, Some("en-US")).tag, "en");
        assert_eq!(pick(&catalogs, &ENGLISH, None).tag, "en");
    }

    #[test]
    fn a_picked_catalog_gives_its_own_text() {
        let german = Localizer::from_catalog(&GERMAN);
        assert_eq!(german.tag(), "de");
        assert_eq!(german.text(Message::Save), "Speichern");
    }

    #[test]
    fn every_language_has_a_tag_and_its_own_name() {
        let tags: HashSet<&str> = languages().map(|language| language.tag).collect();
        assert_eq!(tags.len(), languages().count(), "two catalogs share a tag");
        for language in languages() {
            assert!(!language.name.is_empty(), "{} has no name", language.tag);
            assert!(
                language
                    .tag
                    .parse::<unic_langid::LanguageIdentifier>()
                    .is_ok(),
                "{} is not a language tag",
                language.tag
            );
        }
    }

    #[test]
    fn the_english_catalog_is_listed_with_its_name() {
        assert!(languages().any(|language| language
            == Language {
                tag: "en",
                name: "English"
            }));
    }

    #[test]
    fn the_system_language_gives_a_shipped_catalog() {
        let system = Localizer::for_system();
        assert!(CATALOGS.iter().any(|catalog| catalog.tag == system.tag()));
    }
}
