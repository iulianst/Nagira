//! The right-click menu of the page. It is the page's own, because the one of a field knows neither a selection
//! over several blocks nor the document's history, and tables and rules have no field.

use nagira_core::history::StepKind;
use nagira_i18n::Message;
use nagira_markdown::flowchart::ChartPart;
use rune::{PointerPress, PopupItem, PopupMenu, Shortcut, Tx};

use super::Page;
use super::diagram::PartPlace;
use super::on_block::show_source;
use super::replaced::copy;
use crate::diagrams::Owner;
use crate::document::undo::Way;
use crate::links::expect_rest;
use crate::undo::{can_go, go, show_caret};
use crate::view::SELECT_ALL;
use crate::{State, commands};

/// What the menu offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Command {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Undo,
    Redo,
    /// Goes to the code of the diagram with the caret.
    ShowSource,
    DeleteDiagram,
    /// Makes a box behind the one that is selected, or one alone in the diagram with the caret.
    AddBox,
    /// Deletes the box or the arrow that is selected.
    DeletePart,
}

impl Command {
    const CLIPBOARD: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::SelectAll];
    const HISTORY: [Self; 2] = [Self::Undo, Self::Redo];
    const DIAGRAM: [Self; 2] = [Self::ShowSource, Self::DeleteDiagram];
    const CHART: [Self; 2] = [Self::AddBox, Self::DeletePart];

    /// The id of its item, its name, and the shortcut that does the same.
    const fn shown(self) -> (&'static str, Message, Option<&'static str>) {
        match self {
            Self::Cut => ("cut", Message::Cut, Some("mod+x")),
            Self::Copy => ("copy", Message::Copy, Some("mod+c")),
            Self::Paste => ("paste", Message::Paste, Some("mod+v")),
            Self::SelectAll => (SELECT_ALL, Message::SelectAll, Some("mod+a")),
            Self::Undo => ("undo", Message::Undo, Some("mod+z")),
            Self::Redo => ("redo", Message::Redo, Some("mod+y")),
            Self::ShowSource => ("show-in-source", Message::ShowInSource, None),
            Self::DeleteDiagram => ("delete-diagram", Message::DeleteDiagram, None),
            Self::AddBox => ("add-box", Message::AddBox, Some("mod+enter")),
            Self::DeletePart => ("delete-element", Message::DeleteElement, None),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        let all = Self::CLIPBOARD
            .into_iter()
            .chain(Self::HISTORY)
            .chain(Self::DIAGRAM)
            .chain(Self::CHART);
        all.into_iter().find(|command| command.shown().0 == id)
    }

    /// What there is for the diagram with the caret, or for the part of it that is selected. One that is not a flowchart, or
    /// cannot be changed here, takes no box.
    fn of_chart(s: &State) -> &'static [Self] {
        let part = s.page.as_ref().and_then(Page::own_part);
        match part.map(|own| own.part) {
            Some(ChartPart::Box(_)) => &Self::CHART,
            Some(ChartPart::Arrow(_)) => &[Self::DeletePart],
            None if s.takes_new_box() => &[Self::AddBox],
            None => &[],
        }
    }

    /// Whether it does anything now. `can_paste` says whether the clipboard has text.
    fn is_usable(self, s: &State, can_paste: bool) -> bool {
        let page = s.page.as_ref();
        match self {
            Self::Cut | Self::Copy => page.is_some_and(Page::has_selection),
            Self::Paste => can_paste && takes_paste(s),
            // Two of these are only there for a diagram.
            Self::SelectAll | Self::ShowSource | Self::DeleteDiagram => true,
            Self::Undo => can_go(s, Way::Undo),
            Self::Redo => can_go(s, Way::Redo),
            Self::AddBox => s.takes_new_box(),
            Self::DeletePart => s.seen_part().is_some(),
        }
    }

    fn item(self, s: &State, can_paste: bool) -> PopupItem {
        let (id, name, shortcut) = self.shown();
        let item = PopupItem::new(id, s.localizer.text(name)).enabled(self.is_usable(s, can_paste));
        match shortcut.and_then(|keys| keys.parse::<Shortcut>().ok()) {
            Some(shortcut) => item.key_equivalent(shortcut),
            None => item,
        }
    }

    /// Does it. What moves the caret gives the focus back to the text, so that Rune scrolls to it.
    fn run(self, s: &mut State, tx: &mut Tx) {
        match self {
            Self::Cut => s.on_return(tx, cut),
            Self::Copy => s.when_written(tx, copy),
            Self::Paste => tx.request_paste(),
            Self::SelectAll => s.when_written(tx, |s, _| {
                s.on_page(|page, doc| {
                    if page.is_formula_open() {
                        page.select_tex();
                    } else if page.is_text_open() {
                        page.select_text();
                    } else if !page.leave_part(doc.text()) {
                        page.select_all(doc.text());
                    }
                });
            }),
            Self::Undo => s.on_return(tx, |s, tx| go(s, tx, Way::Undo)),
            Self::Redo => s.on_return(tx, |s, tx| go(s, tx, Way::Redo)),
            Self::ShowSource => show_own_source(s, tx),
            Self::DeleteDiagram => {
                let diagram = own_diagram(s);
                s.on_return(tx, move |s, tx| {
                    if own_diagram(s) == diagram {
                        delete_diagram(s, tx);
                    }
                });
            }
            Self::AddBox => change_chart(s, tx, State::new_box),
            Self::DeletePart => change_chart(s, tx, State::delete_part),
        }
    }
}

/// Opens the menu, once the text being composed is written and the system has said what kind of content the
/// clipboard has. That does not read it.
pub(super) fn open(s: &mut State, at: PointerPress, tx: &mut Tx) {
    s.when_written(tx, move |_, tx| {
        tx.clipboard_formats(move |s: &mut State, formats, tx| {
            let can_paste = formats.iter().any(|format| is_text(format));
            let items = |group: &[Command]| {
                group
                    .iter()
                    .map(|command| command.item(s, can_paste))
                    .collect::<Vec<_>>()
            };
            let menu = PopupMenu::new()
                .items(items(&Command::CLIPBOARD))
                .separator()
                .items(items(&Command::HISTORY))
                .separator();
            let menu = commands::with_commands(s, menu);
            let (diagram, part) = (own_diagram(s), selected_part(s));
            let menu = match Command::of_chart(s) {
                [] => menu,
                of_chart => menu.separator().items(items(of_chart)),
            };
            let menu = if diagram.is_some() {
                menu.separator().items(items(&Command::DIAGRAM))
            } else {
                menu
            };
            tx.popup_menu(menu, at, move |s: &mut State, picked, tx| {
                let Some(id) = picked else {
                    return;
                };
                if let Some(command) = Command::from_id(id) {
                    // The file can have changed while the menu was open. The caret is on another diagram then, or on all of
                    // the one whose part was selected.
                    let is_of_diagram =
                        Command::DIAGRAM.contains(&command) || Command::CHART.contains(&command);
                    let is_there = if is_of_diagram {
                        own_diagram(s) == diagram && selected_part(s) == part
                    } else {
                        Command::HISTORY.contains(&command)
                            || part.is_none()
                            || selected_part(s) == part
                    };
                    if is_there {
                        command.run(s, tx);
                    }
                } else if let Some(command) = commands::Command::from_id(id) {
                    command.run(s, tx);
                }
            });
        });
    });
}

impl Page {
    /// Whether there is something to copy.
    fn has_selection(&self) -> bool {
        match self.selected_tex() {
            Some(tex) => !tex.is_empty(),
            None if self.own_part().is_some() => !self.selected_in_text().is_empty(),
            None => !self.ends().range().is_empty() || self.own_drawn().is_some(),
        }
    }
}

/// Whether a format on the clipboard is plain text. X11 has names for it that are not MIME types.
fn is_text(format: &str) -> bool {
    format.starts_with("text/plain") || ["UTF8_STRING", "STRING", "TEXT"].contains(&format)
}

fn cut(s: &mut State, tx: &mut Tx) {
    copy(s, tx);
    s.on_page(|page, doc| page.recorded(doc, StepKind::Cut, Page::delete_selected));
    s.tell_refused_text(tx);
    show_caret(s, tx);
}

/// Whether a text can go where the caret is. Some shapes have none.
fn takes_paste(s: &State) -> bool {
    let Some((page, doc)) = s.page.as_ref().zip(s.doc.as_ref()) else {
        return false;
    };
    page.own_part()
        .is_none_or(|own| page.text_of_part(doc.text(), own).is_some())
}

/// Which diagram has the caret, or a part that is selected.
fn own_diagram(s: &State) -> Option<Owner> {
    let (page, doc) = s.page.as_ref().zip(s.doc.as_ref())?;
    page.diagram_here(doc.text()).map(|_| s.diagram_owner())
}

/// The part that is selected, and in which diagram.
fn selected_part(s: &State) -> Option<(Owner, PartPlace)> {
    let own = s.page.as_ref()?.own_part()?;
    Some((s.diagram_owner(), own))
}

/// Shows the code of the diagram with the caret in Source Edit, at the part that is selected or the line that its
/// reason names.
fn show_own_source(s: &mut State, tx: &mut Tx) {
    let Some((page, doc)) = s.page.as_ref().zip(s.doc.as_ref()) else {
        return;
    };
    if page.own_part().is_some() {
        let at = page.caret();
        expect_rest(s, tx);
        s.when_written(tx, move |s, tx| s.show_source_at(at, tx));
    } else if let Some(piece) = page.own_diagram(doc.text()) {
        let id = page.ids[piece];
        expect_rest(s, tx);
        show_source(s, tx, id);
    }
}

/// Does `change` with the diagram or the part that has the caret, and shows what is selected then.
fn change_chart(s: &mut State, tx: &mut Tx, change: fn(&mut State, &mut Tx)) {
    let own = (own_diagram(s), selected_part(s));
    expect_rest(s, tx);
    s.on_return(tx, move |s, tx| {
        if (own_diagram(s), selected_part(s)) == own {
            change(s, tx);
        }
    });
}

fn delete_diagram(s: &mut State, tx: &mut Tx) {
    s.on_page(|page, doc| {
        if page.diagram_here(doc.text()).is_some() {
            page.leave_part(doc.text());
            page.recorded(doc, StepKind::DeleteDiagram, Page::delete_selected);
            doc.end_run();
        }
    });
    show_caret(s, tx);
}

#[cfg(test)]
mod tests;
