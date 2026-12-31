//! What the page says about the diagram with the caret: that it cannot be changed, or why an edit of it was refused.

use nagira_i18n::{Localizer, Message};
use nagira_markdown::code_of;
use nagira_markdown::flowchart::Refused;
use rune::tok::Theme;
use rune::{El, LiveRegion, Tx};

use crate::State;
use crate::diagrams::Failure;
use crate::page::formula::note_in_panel;
use crate::view::diagrams::reason;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::page) enum Note {
    /// It is drawn, but which box is where is not known, or it has none.
    SourceOnly,
    /// The code of now cannot be drawn. The last drawing is still there.
    Failed(Failure),
    /// The last key could not delete the part.
    Refused(Refused),
}

impl Note {
    pub(in crate::page) fn text(&self, localizer: &Localizer) -> String {
        match self {
            Self::SourceOnly => localizer.text(Message::DiagramSourceOnly),
            Self::Failed(failure) => reason(failure, localizer),
            Self::Refused(Refused::Counted) => localizer.text(Message::ArrowsCounted),
            Self::Refused(Refused::Unwritable | Refused::TooLarge) => {
                localizer.text(Message::DeleteRefused)
            }
        }
    }
}

impl State {
    /// What there is to say about the diagram with the caret. One without any drawing has its reason in its place.
    pub(in crate::page) fn diagram_note(&self) -> Option<Note> {
        let (page, doc) = self.page.as_ref().zip(self.doc.as_ref())?;
        let piece = page.diagram_here(doc.text())?;
        let code = code_of(doc.text(), &page.split.pieces, piece);
        let owner = (self.page_count, page.ids[piece]);
        let seen = self.diagrams.seen(owner, &code)?;
        if let Some(failure) = seen.failure {
            return Some(Note::Failed(failure));
        }
        if seen.picture.places.is_none() {
            return Some(Note::SourceOnly);
        }
        page.refused.map(Note::Refused)
    }

    /// Tells assistive tools why a key did nothing.
    pub(super) fn tell_diagram_note(&self, tx: &mut Tx) {
        if let Some(note) = self.diagram_note() {
            tx.announce(note.text(&self.localizer), LiveRegion::Polite);
        }
    }
}

/// What the panel shows of it.
pub(in crate::page) fn panel(s: &State, t: &Theme) -> Option<El> {
    let note = s.diagram_note()?;
    Some(note_in_panel(note.text(&s.localizer), t))
}
