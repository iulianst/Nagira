use nagira_core::settings::Settings;
use rune::{PopupEntry, Runtime};

use super::*;
use crate::document::Document;
use crate::edit_tests::{hit, press as app_key, primary_shift, typed};
use crate::page::tests::{assert_focused, open, put_caret, shown, state as page_state, text};
use crate::style::ICON_BUTTON;
use crate::tests::helpers::{click, env, settle};
use crate::view;
use crate::view::panel::PANEL_WIDTH;

fn has(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

fn press_button(rt: &mut Runtime<State>, key: &str) {
    click(rt, key);
    settle(rt);
}

fn label(rt: &Runtime<State>, key: &str) -> String {
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.and_then(|e| e.label.clone()).unwrap_or_default()
}

/// The page of `text` in a window `width` points wide.
fn open_in(text: &str, width: f32) -> Runtime<State> {
    let mut rt = Runtime::new(page_state(text, 1), view, (width, 700.0), env());
    settle(&mut rt);
    rt
}

#[test]
fn the_buttons_are_in_edit_mode_only() {
    let mut rt = open("a|");
    assert!(has(&rt, "bold") && has(&rt, TYPE_KEY));
    app_key(&mut rt, primary_shift('2'));
    settle(&mut rt);
    assert!(!has(&rt, "bold") && !has(&rt, TYPE_KEY));
}

#[test]
fn a_button_changes_the_text_and_leaves_the_focus_there() {
    let mut rt = open("on|e\n");
    press_button(&mut rt, "bold");
    assert_eq!(shown(&rt), "**on|e**\n");
    assert_focused(&rt, "after the button");
    hit(&mut rt, typed("x"));
    assert_eq!(shown(&rt), "**onx|e**\n");
}

#[test]
fn a_greyed_button_does_nothing_and_leaves_the_focus() {
    let mut rt = open("```\non|e\n```\n");
    press_button(&mut rt, "bold");
    assert_eq!(shown(&rt), "```\non|e\n```\n");
    assert_focused(&rt, "after the button");
}

#[test]
fn a_button_beside_a_word_is_for_the_text_typed_next() {
    let mut rt = open("one |\n");
    press_button(&mut rt, "italic");
    assert_eq!(text(&rt), "one \n");
    hit(&mut rt, typed("x"));
    settle(&mut rt);
    assert_eq!(shown(&rt), "one *x|*\n");
}

#[test]
fn the_button_of_the_types_names_the_block_with_the_caret() {
    let mut rt = open("# a|\n\nb\n\n```\nc\n```\n\n---\n");
    assert_eq!(label(&rt, TYPE_KEY), "Block type: Heading 1");
    for (word, name) in [("b", "Paragraph"), ("c", "Code block")] {
        let place = text(&rt).find(word).expect("the word") as u32;
        put_caret(&mut rt, place);
        assert_eq!(label(&rt, TYPE_KEY), format!("Block type: {name}"));
    }
}

#[test]
fn the_list_of_the_types_changes_the_block() {
    let mut rt = open("on|e\n");
    press_button(&mut rt, TYPE_KEY);
    let menu = rt.popup_menu().expect("the list");
    let checked = menu.entries().iter().filter_map(|entry| match entry {
        PopupEntry::Item(item) if item.is_checked() => Some(item.id().to_owned()),
        _ => None,
    });
    assert_eq!(checked.collect::<Vec<_>>(), ["paragraph"]);
    rt.resolve_popup(Some("heading-3")).expect("the item");
    settle(&mut rt);
    assert_eq!(shown(&rt), "### on|e\n");
    assert_focused(&rt, "after the list");
}

#[test]
fn a_narrow_toolbar_has_one_menu() {
    let mut rt = open_in("one\n", 700.0);
    assert_eq!(rt.state.settings, Settings::default());
    assert!(has(&rt, MENU_KEY) && !has(&rt, "bold"));
    press_button(&mut rt, MENU_KEY);
    rt.resolve_popup(Some("bold")).expect("the item");
    settle(&mut rt);
    assert_eq!(text(&rt), "**one**\n");
    assert!(has(&open_in("one\n", 900.0), "bold"));
}

/// The buttons fit where they are shown, also beside the note about unsaved edits.
#[test]
fn the_wide_toolbar_fits() {
    let window = WIDE + PANEL_WIDTH + ICON_BUTTON + 1.0;
    let mut rt = open_in("one\n", window);
    hit(&mut rt, typed("x"));
    settle(&mut rt);
    let elements = rt.elements();
    let right = |key: &str| {
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.map_or(0.0, |e| e.rect[0] + e.rect[2])
    };
    let note = elements
        .iter()
        .find(|e| e.text.as_deref() == Some("Unsaved changes"))
        .expect("the note");
    assert!(right("quote") > 0.0 && right("quote") <= note.rect[0]);
    assert!(note.rect[0] + note.rect[2] <= window);
}

#[test]
fn the_note_about_unsaved_edits_stays_in_the_window() {
    for locale in ["en-US", "es-ES", "fr-FR"] {
        for width in [600.0, 642.0, 700.0] {
            let mut s = page_state("one\n", 1);
            s.localizer = nagira_i18n::Localizer::for_locale(Some(locale)).into();
            s.panel_open = false;
            let mut rt = Runtime::new(s, view, (width, 700.0), env());
            settle(&mut rt);
            put_caret(&mut rt, 0);
            hit(&mut rt, typed("Q"));
            settle(&mut rt);
            assert!(rt.state.doc.as_ref().is_some_and(Document::is_dirty));
            let note = rt.state.localizer.text(Message::UnsavedChanges);
            let elements = rt.elements();
            let shown = elements.iter().find(|e| e.text.as_deref() == Some(&*note));
            let right = shown.map_or(f32::MAX, |e| e.rect[0] + e.rect[2]);
            assert!(right <= width, "{locale} at {width}: {right}");
        }
    }
}
