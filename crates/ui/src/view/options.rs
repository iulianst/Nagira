//! The settings dialog.

use crate::icons;
use crate::images::set_web_images;
use crate::language;
use crate::preferences::{accent_color, set_accent, set_language, set_theme};
use crate::style::{BORDER_WIDTH, CHOICE_GAP, choice, icon_button, scrim};
use crate::{State, close_dialog};
use nagira_core::settings::{Accent, ThemeMode};
use nagira_i18n::{Localizer, Message};
use rune::tok::{self, type_};
use rune::{Cursor, El, ScrollSpec, Tx, col, el, row, spacer, text};

/// The settings dialog over the window: a scrim that dims the window, with the card holding the
/// theme and accent choices. The card is modal, so a press on the scrim or Escape closes it.
pub(crate) fn settings_scrim(
    s: &State,
    t: &tok::Theme,
    dark: bool,
    system_accent: rune::Color,
) -> El {
    let link = accent_color(s.settings.accent, dark, system_accent);
    let localizer = &s.localizer;
    let title = localizer.text(Message::Settings);
    let card = col()
        .key("settings-dialog")
        .role("dialog")
        .label(title.clone())
        .modal(true, close_dialog)
        .w(SETTINGS_WIDTH)
        .padding(SETTINGS_PAD)
        .gap(SETTINGS_GAP)
        .radius(SETTINGS_RADIUS)
        .fill(t.card)
        .border(BORDER_WIDTH, t.separator)
        .child(
            row()
                .w_full()
                .items_center()
                .child(text(title).font(type_::TITLE).color(t.text))
                .child(spacer())
                .child(
                    icon_button(
                        "settings-close",
                        &icons::CLOSE,
                        localizer.text(Message::CloseSettings),
                        t,
                    )
                    .on_press(close_dialog),
                ),
        );
    // In a low window the choices scroll below the title.
    let choices = col()
        .key("settings-choices")
        .w_full()
        .shrink()
        .gap(SETTINGS_GAP)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(setting_group(
            localizer.text(Message::Theme),
            t,
            ThemeMode::ALL
                .into_iter()
                .map(|mode| theme_choice(localizer, mode, s.settings.theme, link, t)),
        ))
        .child(setting_group(
            localizer.text(Message::Accent),
            t,
            Accent::ALL.into_iter().map(|accent| {
                let color = accent_color(accent, dark, system_accent);
                accent_swatch(localizer, accent, s.settings.accent, color, t)
            }),
        ))
        .child(language_group(s, t, link))
        // A phone cannot load them yet.
        .child(if s.phone.is_none() {
            web_images_group(s, t, link)
        } else {
            el()
        });
    scrim("settings-scrim", card.max_h_full().child(choices))
}

/// A titled group of settings choices, laid out in one row.
pub(crate) fn setting_group(
    title: String,
    t: &tok::Theme,
    choices: impl Iterator<Item = El>,
) -> El {
    col()
        .w_full()
        .gap(SETTINGS_GROUP_GAP)
        .child(text(title).font(type_::LABEL).color(t.text_secondary))
        .child(row().w_full().gap(CHOICE_GAP).children(choices))
}

/// The switch for images from the web, with what turning it on means.
pub(crate) fn web_images_group(s: &State, t: &tok::Theme, link: rune::Color) -> El {
    let choice_of = |is_on: bool, message| {
        let is_current = s.settings.web_images == is_on;
        let key = format!("web-images-{}", if is_on { "on" } else { "off" });
        choice(key, s.localizer.text(message), is_current, link, t)
            .grow(1.0)
            .on_press(move |s: &mut State| set_web_images(s, is_on))
    };
    let choices = [(false, Message::Off), (true, Message::On)];
    let choices = choices.map(|(is_on, message)| choice_of(is_on, message));
    let title = s.localizer.text(Message::WebImages);
    setting_group(title, t, choices.into_iter()).child(
        text(s.localizer.text(Message::WebImagesNote))
            .font(type_::LABEL)
            .color(t.text_secondary)
            .wrap(),
    )
}

/// The language picker: the system's language first, then each language the app ships, one row
/// each. The language in effect is filled with the accent.
pub(crate) fn language_group(s: &State, t: &tok::Theme, link: rune::Color) -> El {
    let current = s.settings.language.as_deref();
    let system = choice(
        "language-system".to_owned(),
        s.localizer.text(Message::LanguageSystem),
        current.is_none(),
        link,
        t,
    )
    .w_full()
    .on_press(|s: &mut State, tx: &mut Tx| set_language(s, tx, None));
    let shipped = nagira_i18n::languages().map(|language| {
        choice(
            format!("language-{}", language.tag),
            language.name.to_owned(),
            current == Some(language.tag),
            link,
            t,
        )
        .w_full()
        .on_press(move |s: &mut State, tx: &mut Tx| {
            set_language(s, tx, Some(language.tag.to_owned()));
        })
    });
    col()
        .w_full()
        .gap(SETTINGS_GROUP_GAP)
        .child(
            text(s.localizer.text(Message::Language))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .children(std::iter::once(system).chain(shipped))
}

/// A theme choice: the one in effect is filled with the accent.
pub(crate) fn theme_choice(
    localizer: &Localizer,
    mode: ThemeMode,
    current: ThemeMode,
    link: rune::Color,
    t: &tok::Theme,
) -> El {
    choice(
        format!("theme-{mode:?}"),
        language::theme_name(localizer, mode),
        mode == current,
        link,
        t,
    )
    .grow(1.0)
    .on_press(move |s: &mut State| set_theme(s, mode))
}

/// An accent swatch: a disc in the accent's color, ringed when it is the current choice.
pub(crate) fn accent_swatch(
    localizer: &Localizer,
    accent: Accent,
    current: Accent,
    color: rune::Color,
    t: &tok::Theme,
) -> El {
    let ring = if accent == current {
        t.text
    } else {
        rune::Color::TRANSPARENT
    };
    el().key(format!("accent-{accent:?}"))
        .role("button")
        .label(language::accent_label(localizer, accent))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(SWATCH_SIZE, SWATCH_SIZE)
        .radius(SWATCH_SIZE / 2.0)
        .fill(color)
        .border(SWATCH_RING, ring)
        .on_press(move |s: &mut State| set_accent(s, accent))
}

/// Width of the settings dialog, in points.
pub(crate) const SETTINGS_WIDTH: f32 = 320.0;

/// Inner padding of the settings dialog, in points.
pub(crate) const SETTINGS_PAD: f32 = 18.0;

/// Space between the dialog's title row and its groups, in points.
pub(crate) const SETTINGS_GAP: f32 = 14.0;

/// Space between a group's title and its choices, in points.
pub(crate) const SETTINGS_GROUP_GAP: f32 = 8.0;

/// Corner radius of the settings dialog, in points.
pub(crate) const SETTINGS_RADIUS: f32 = 10.0;

/// Height of a text choice in the settings dialog, in points.
pub(crate) const CHOICE_HEIGHT: f32 = 30.0;

/// Diameter of an accent swatch, in points.
pub(crate) const SWATCH_SIZE: f32 = 26.0;

/// Width of the ring around the chosen accent swatch, in points.
pub(crate) const SWATCH_RING: f32 = 2.0;
