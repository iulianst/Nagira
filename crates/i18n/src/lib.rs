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
    ChangedAgainQuestion,
    ReadMode,
    SourceMode,
    EditMode,
    EditModes,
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
    Language,
    WebImages,
    WebImagesNote,
    On,
    Off,
    LanguageSystem,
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
    UndoSteps,
    RedoSteps,
    StepTyping,
    StepDeletion,
    StepLineBreak,
    StepPaste,
    StepCut,
    StepIndent,
    StepTaskBox,
    StepMove,
    StepOther,
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    Link,
    EditLink,
    Paragraph,
    Heading,
    HeadingLevel,
    BulletedList,
    NumberedList,
    TaskList,
    Quote,
    CodeBlock,
    BlockType,
    OtherBlock,
    Format,
    Numbering,
    RestartNumbering,
    ContinueNumbering,
    CodeLanguage,
    CopyCode,
    Copied,
    Table,
    InsertTable,
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    DeleteRow,
    DeleteColumn,
    DeleteTable,
    TableRow,
    TableColumn,
    LinkText,
    LinkAddress,
    LinkAddressFixed,
    FormRefused,
    Apply,
    Close,
    Minimize,
    Maximize,
    Restore,
    ContextMenu,
    SaveFailed,
    OpenFailed,
    OwnFilesFailed,
    Ok,
    AddressFailed,
    OnlyMarkdown,
    OtherComputer,
    AddressKind,
    SiteName,
    FileNotFound,
    HeadingNotFound,
    NoFolder,
    OpenLink,
    CopyLinkAddress,
    Diagram,
    DiagramType,
    DiagramTooLarge,
    DiagramLine,
    DiagramFailed,
    /// In place of a flowchart without a box.
    EmptyFlowchart,
    /// In place of a diagram without code.
    EmptyDiagram,
    ShowInSource,
    DeleteDiagram,
    /// The command that makes a new box.
    AddBox,
    /// The command that deletes the box or the arrow that is selected.
    DeleteElement,
    /// The name of that step, and told once it is made.
    NewBox,
    DeleteBox,
    DeleteArrow,
    /// Told once it is deleted, with `name`.
    DeletedBox,
    /// Told once it is deleted, with `from` and `to`.
    DeletedArrow,
    DiagramSourceOnly,
    /// Why a box or an arrow stays.
    DeleteRefused,
    ArrowsCounted,
    TextRefused,
    /// Why no new box is made.
    NewBoxRefused,
    GrowsTooLarge,
    /// With the number `count`.
    LinesNotShown,
    /// With the numbers `boxes` and `arrows`.
    FlowchartName,
    /// What Enter does on a flowchart.
    EnterEdits,
    /// With the text `name`.
    BoxName,
    /// Which box it is, `number`, of how many, `count`.
    BoxPlace,
    /// Where the arrows of a box go: `names`, and how many they are, `count`.
    ArrowsTo,
    /// With its ends, `from` and `to`.
    ArrowName,
    Formula,
    FormulaRefused,
    FormulaFailed,
    BoxNumerator,
    BoxDenominator,
    BoxPower,
    BoxIndex,
    BoxRoot,
    BoxRootIndex,
    BoxAbove,
    BoxBelow,
    BoxBrackets,
    BoxText,
    BoxGroup,
    BoxCell,
}

impl Message {
    /// Every message, for checks that cover the whole catalog.
    pub const ALL: [Self; 157] = [
        Self::Save,
        Self::Discard,
        Self::Overwrite,
        Self::ReloadFromDisk,
        Self::Cancel,
        Self::UnsavedQuestion,
        Self::ChangedQuestion,
        Self::ChangedAgainQuestion,
        Self::ReadMode,
        Self::SourceMode,
        Self::EditMode,
        Self::EditModes,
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
        Self::Language,
        Self::WebImages,
        Self::WebImagesNote,
        Self::On,
        Self::Off,
        Self::LanguageSystem,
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
        Self::UndoSteps,
        Self::RedoSteps,
        Self::StepTyping,
        Self::StepDeletion,
        Self::StepLineBreak,
        Self::StepPaste,
        Self::StepCut,
        Self::StepIndent,
        Self::StepTaskBox,
        Self::StepMove,
        Self::StepOther,
        Self::Bold,
        Self::Italic,
        Self::Strikethrough,
        Self::InlineCode,
        Self::Link,
        Self::EditLink,
        Self::Paragraph,
        Self::Heading,
        Self::HeadingLevel,
        Self::BulletedList,
        Self::NumberedList,
        Self::TaskList,
        Self::Quote,
        Self::CodeBlock,
        Self::BlockType,
        Self::OtherBlock,
        Self::Format,
        Self::Numbering,
        Self::RestartNumbering,
        Self::ContinueNumbering,
        Self::CodeLanguage,
        Self::CopyCode,
        Self::Copied,
        Self::Table,
        Self::InsertTable,
        Self::RowAbove,
        Self::RowBelow,
        Self::ColumnLeft,
        Self::ColumnRight,
        Self::DeleteRow,
        Self::DeleteColumn,
        Self::DeleteTable,
        Self::TableRow,
        Self::TableColumn,
        Self::LinkText,
        Self::LinkAddress,
        Self::LinkAddressFixed,
        Self::FormRefused,
        Self::Apply,
        Self::Close,
        Self::Minimize,
        Self::Maximize,
        Self::Restore,
        Self::ContextMenu,
        Self::SaveFailed,
        Self::OpenFailed,
        Self::OwnFilesFailed,
        Self::Ok,
        Self::AddressFailed,
        Self::OnlyMarkdown,
        Self::OtherComputer,
        Self::AddressKind,
        Self::SiteName,
        Self::FileNotFound,
        Self::HeadingNotFound,
        Self::NoFolder,
        Self::OpenLink,
        Self::CopyLinkAddress,
        Self::Diagram,
        Self::DiagramType,
        Self::DiagramTooLarge,
        Self::DiagramLine,
        Self::DiagramFailed,
        Self::EmptyFlowchart,
        Self::EmptyDiagram,
        Self::ShowInSource,
        Self::DeleteDiagram,
        Self::AddBox,
        Self::DeleteElement,
        Self::NewBox,
        Self::DeleteBox,
        Self::DeleteArrow,
        Self::DeletedBox,
        Self::DeletedArrow,
        Self::DiagramSourceOnly,
        Self::DeleteRefused,
        Self::ArrowsCounted,
        Self::TextRefused,
        Self::NewBoxRefused,
        Self::GrowsTooLarge,
        Self::LinesNotShown,
        Self::FlowchartName,
        Self::EnterEdits,
        Self::BoxName,
        Self::BoxPlace,
        Self::ArrowsTo,
        Self::ArrowName,
        Self::Formula,
        Self::FormulaRefused,
        Self::FormulaFailed,
        Self::BoxNumerator,
        Self::BoxDenominator,
        Self::BoxPower,
        Self::BoxIndex,
        Self::BoxRoot,
        Self::BoxRootIndex,
        Self::BoxAbove,
        Self::BoxBelow,
        Self::BoxBrackets,
        Self::BoxText,
        Self::BoxGroup,
        Self::BoxCell,
    ];

    /// The message's id in the catalogs.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "one line for each message")]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::Discard => "discard",
            Self::Overwrite => "overwrite",
            Self::ReloadFromDisk => "reload-from-disk",
            Self::Cancel => "cancel",
            Self::UnsavedQuestion => "unsaved-question",
            Self::ChangedQuestion => "changed-question",
            Self::ChangedAgainQuestion => "changed-again-question",
            Self::ReadMode => "mode-read",
            Self::SourceMode => "mode-source",
            Self::EditMode => "mode-edit",
            Self::EditModes => "edit-modes",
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
            Self::Language => "language",
            Self::WebImages => "web-images",
            Self::WebImagesNote => "web-images-note",
            Self::On => "on",
            Self::Off => "off",
            Self::LanguageSystem => "language-system",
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
            Self::UndoSteps => "undo-steps",
            Self::RedoSteps => "redo-steps",
            Self::StepTyping => "step-typing",
            Self::StepDeletion => "step-deletion",
            Self::StepLineBreak => "step-line-break",
            Self::StepPaste => "step-paste",
            Self::StepCut => "step-cut",
            Self::StepIndent => "step-indent",
            Self::StepTaskBox => "step-task-box",
            Self::StepMove => "step-move",
            Self::StepOther => "step-other",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Strikethrough => "strikethrough",
            Self::InlineCode => "inline-code",
            Self::Link => "link",
            Self::EditLink => "edit-link",
            Self::Paragraph => "paragraph",
            Self::Heading => "heading",
            Self::HeadingLevel => "heading-level",
            Self::BulletedList => "bulleted-list",
            Self::NumberedList => "numbered-list",
            Self::TaskList => "task-list",
            Self::Quote => "quote",
            Self::CodeBlock => "code-block",
            Self::BlockType => "block-type",
            Self::OtherBlock => "other-block",
            Self::Format => "format",
            Self::Numbering => "numbering",
            Self::RestartNumbering => "restart-numbering",
            Self::ContinueNumbering => "continue-numbering",
            Self::CodeLanguage => "code-language",
            Self::CopyCode => "copy-code",
            Self::Copied => "copied",
            Self::Table => "table",
            Self::InsertTable => "insert-table",
            Self::RowAbove => "row-above",
            Self::RowBelow => "row-below",
            Self::ColumnLeft => "column-left",
            Self::ColumnRight => "column-right",
            Self::DeleteRow => "delete-row",
            Self::DeleteColumn => "delete-column",
            Self::DeleteTable => "delete-table",
            Self::TableRow => "table-row",
            Self::TableColumn => "table-column",
            Self::LinkText => "link-text",
            Self::LinkAddress => "link-address",
            Self::LinkAddressFixed => "link-address-fixed",
            Self::FormRefused => "form-refused",
            Self::Apply => "apply",
            Self::Close => "close",
            Self::Minimize => "minimize",
            Self::Maximize => "maximize",
            Self::Restore => "restore",
            Self::ContextMenu => "context-menu",
            Self::SaveFailed => "save-failed",
            Self::OpenFailed => "open-failed",
            Self::OwnFilesFailed => "own-files-failed",
            Self::Ok => "ok",
            Self::AddressFailed => "address-failed",
            Self::OnlyMarkdown => "only-markdown",
            Self::OtherComputer => "other-computer",
            Self::AddressKind => "address-kind",
            Self::SiteName => "site-name",
            Self::FileNotFound => "file-not-found",
            Self::HeadingNotFound => "heading-not-found",
            Self::NoFolder => "no-folder",
            Self::OpenLink => "open-link",
            Self::CopyLinkAddress => "copy-link-address",
            Self::Diagram => "diagram",
            Self::DiagramType => "diagram-type",
            Self::DiagramTooLarge => "diagram-too-large",
            Self::DiagramLine => "diagram-line",
            Self::EmptyFlowchart => "empty-flowchart",
            Self::EmptyDiagram => "empty-diagram",
            Self::DiagramFailed => "diagram-failed",
            Self::ShowInSource => "show-in-source",
            Self::DeleteDiagram => "delete-diagram",
            Self::AddBox => "add-box",
            Self::DeleteElement => "delete-element",
            Self::NewBox => "new-box",
            Self::DeleteBox => "delete-box",
            Self::DeleteArrow => "delete-arrow",
            Self::DeletedBox => "deleted-box",
            Self::DeletedArrow => "deleted-arrow",
            Self::DiagramSourceOnly => "diagram-source-only",
            Self::DeleteRefused => "delete-refused",
            Self::ArrowsCounted => "arrows-counted",
            Self::NewBoxRefused => "new-box-refused",
            Self::TextRefused => "text-refused",
            Self::GrowsTooLarge => "grows-too-large",
            Self::LinesNotShown => "lines-not-shown",
            Self::FlowchartName => "flowchart-name",
            Self::EnterEdits => "enter-edits",
            Self::BoxName => "box-name",
            Self::BoxPlace => "box-place",
            Self::ArrowsTo => "arrows-to",
            Self::ArrowName => "arrow-name",
            Self::Formula => "formula",
            Self::FormulaRefused => "formula-refused",
            Self::FormulaFailed => "formula-failed",
            Self::BoxNumerator => "box-numerator",
            Self::BoxDenominator => "box-denominator",
            Self::BoxPower => "box-power",
            Self::BoxIndex => "box-index",
            Self::BoxRoot => "box-root",
            Self::BoxRootIndex => "box-root-index",
            Self::BoxAbove => "box-above",
            Self::BoxBelow => "box-below",
            Self::BoxBrackets => "box-brackets",
            Self::BoxText => "box-text",
            Self::BoxGroup => "box-group",
            Self::BoxCell => "box-cell",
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

/// The source catalog, American English. Every other catalog must define the same messages, and it
/// is the text shown when no catalog matches the language.
const ENGLISH: Catalog = Catalog {
    tag: "en-US",
    name: "English (United States)",
    source: include_str!("../locales/en-US.ftl"),
};

const ENGLISH_UK: Catalog = Catalog {
    tag: "en-GB",
    name: "English (United Kingdom)",
    source: include_str!("../locales/en-GB.ftl"),
};

const SPANISH: Catalog = Catalog {
    tag: "es-ES",
    name: "Español (España)",
    source: include_str!("../locales/es-ES.ftl"),
};

const FRENCH: Catalog = Catalog {
    tag: "fr-FR",
    name: "Français (France)",
    source: include_str!("../locales/fr-FR.ftl"),
};

/// The catalogs the app ships with, in the order a language picker lists them.
const CATALOGS: &[Catalog] = &[ENGLISH, ENGLISH_UK, SPANISH, FRENCH];

/// Every language the app ships a catalog for, in the order of the catalogs, for a language picker.
pub fn languages() -> impl Iterator<Item = Language> {
    CATALOGS.iter().map(|catalog| Language {
        tag: catalog.tag,
        name: catalog.name,
    })
}

/// The system's language tag, as the operating system reports it, if it reports one.
#[must_use]
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// The primary language subtag of a tag: `fr` for `fr-CA`.
fn primary_subtag(tag: &str) -> &str {
    tag.split('-').next().unwrap_or_default()
}

/// The catalog for the language `tag` (BCP 47, such as `fr-CA`, with `-` or `_`). A catalog whose
/// tag matches exactly wins. Otherwise the first catalog with the same primary subtag does, so
/// `fr-CA` gives `fr-FR`. Otherwise `fallback`.
fn pick<'a>(catalogs: &'a [Catalog], fallback: &'a Catalog, tag: Option<&str>) -> &'a Catalog {
    let Some(tag) = tag else {
        return fallback;
    };
    let tag = tag.replace('_', "-");
    let primary = primary_subtag(&tag);
    catalogs
        .iter()
        .find(|catalog| catalog.tag.eq_ignore_ascii_case(&tag))
        .or_else(|| {
            catalogs
                .iter()
                .find(|catalog| primary_subtag(catalog.tag).eq_ignore_ascii_case(primary))
        })
        .unwrap_or(fallback)
}

/// The messages in one language, ready to format.
pub struct Localizer {
    tag: &'static str,
    bundle: FluentBundle<FluentResource>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer")
            .field("tag", &self.tag)
            .finish_non_exhaustive()
    }
}

impl Localizer {
    /// The messages for the language `tag`, or English when no catalog matches or `tag` is `None`.
    #[must_use]
    pub fn for_locale(tag: Option<&str>) -> Self {
        Self::from_catalog(pick(CATALOGS, &ENGLISH, tag))
    }

    /// The tag of the catalog in use, such as `en-US`.
    pub fn tag(&self) -> &'static str {
        self.tag
    }

    /// The message's text.
    pub fn text(&self, message: Message) -> String {
        self.text_with(message, &[])
    }

    /// The message's text, with `args` filling its placeholders by name.
    pub fn text_with(&self, message: Message, args: &[(&str, &str)]) -> String {
        self.text_with_counts(message, args, &[])
    }

    /// As [`Self::text_with`], with numbers too, by which a catalog chooses its words.
    pub fn text_with_counts(
        &self,
        message: Message,
        args: &[(&str, &str)],
        counts: &[(&str, usize)],
    ) -> String {
        self.format(message, args, counts).0
    }

    fn from_catalog(catalog: &Catalog) -> Self {
        let language = catalog.tag.parse().unwrap_or_default();
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        // Labels carry no invisible bidi marks, so a message's text is exactly its catalog text.
        bundle.set_use_isolating(false);
        // A broken catalog still gives its readable messages. The tests reject it.
        let resource = FluentResource::try_new(catalog.source.to_owned())
            .unwrap_or_else(|(resource, _)| resource);
        // Duplicate ids are rejected by the tests, so a failed add needs no handling here.
        let _ = bundle.add_resource(resource);
        Self {
            tag: catalog.tag,
            bundle,
        }
    }

    /// The formatted text, and any formatting errors. A missing placeholder still gives readable
    /// text, so the errors are for the tests.
    fn format(
        &self,
        message: Message,
        args: &[(&str, &str)],
        counts: &[(&str, usize)],
    ) -> (String, Vec<FluentError>) {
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
        for (name, count) in counts {
            fluent_args.set(*name, *count);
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
    const ARGS: [(&str, &str); 12] = [
        ("name", "notes.md"),
        ("path", "/notes/notes.md"),
        ("mode", "Read"),
        ("accent", "Blue"),
        ("level", "2"),
        ("type", "Quote"),
        ("line", "3"),
        ("row", "2"),
        ("column", "1"),
        ("from", "One"),
        ("to", "Two"),
        ("names", "One, Two"),
    ];

    /// The same for the numbers.
    const COUNTS: [(&str, usize); 4] = [("count", 2), ("number", 1), ("boxes", 2), ("arrows", 1)];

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
                let (_, errors) = localizer.format(message, &ARGS, &COUNTS);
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
        assert_eq!(Localizer::for_locale(Some("de-DE")).tag(), "en-US");
        assert_eq!(Localizer::for_locale(None).tag(), "en-US");
    }

    #[test]
    fn the_catalog_matches_the_primary_language_subtag() {
        let catalogs = [GERMAN];
        for tag in ["de", "de-DE", "de_AT", "DE-ch"] {
            assert_eq!(pick(&catalogs, &ENGLISH, Some(tag)).tag, "de", "{tag}");
        }
        assert_eq!(pick(&catalogs, &ENGLISH, Some("en-US")).tag, "en-US");
        assert_eq!(pick(&catalogs, &ENGLISH, None).tag, "en-US");
    }

    #[test]
    fn an_exact_tag_beats_the_primary_subtag() {
        assert_eq!(Localizer::for_locale(Some("en-GB")).tag(), "en-GB");
        assert_eq!(Localizer::for_locale(Some("en_gb")).tag(), "en-GB");
        assert_eq!(Localizer::for_locale(Some("en-AU")).tag(), "en-US");
        assert_eq!(Localizer::for_locale(Some("fr-CA")).tag(), "fr-FR");
        assert_eq!(Localizer::for_locale(Some("es-MX")).tag(), "es-ES");
    }

    #[test]
    fn a_picked_catalog_gives_its_own_text() {
        let german = Localizer::from_catalog(&GERMAN);
        assert_eq!(german.tag(), "de");
        assert_eq!(german.text(Message::Save), "Speichern");
        let french = Localizer::for_locale(Some("fr-FR"));
        assert_eq!(french.text(Message::Settings), "Paramètres");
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
    fn the_english_catalog_is_listed_first_with_its_name() {
        assert_eq!(
            languages().next(),
            Some(Language {
                tag: "en-US",
                name: "English (United States)"
            })
        );
    }

    #[test]
    fn the_system_language_gives_a_shipped_catalog() {
        let system = Localizer::for_locale(system_locale().as_deref());
        assert!(CATALOGS.iter().any(|catalog| catalog.tag == system.tag()));
    }
}
