//! The texts of the page with drawn formulas. A copy needs them, and Rune gives it no state.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use rune::{SelectedText, TextSelection};

/// Which text of the page it is: the number of its item and, in a table, that of its cell.
pub(crate) type TextAt = (usize, Option<usize>);

struct DrawnText {
    content: String,
    /// The formulas that are drawn, in order.
    places: Vec<Range<usize>>,
}

/// Those that the page has built since the document was read. One stays when its row is far away: a selection can still
/// end there.
#[derive(Clone, Default)]
pub(crate) struct DrawnTexts(Rc<RefCell<HashMap<TextAt, DrawnText>>>);

impl DrawnTexts {
    /// The text at `at` shows `content`, with drawn formulas at these `places`. Without any it is forgotten: a formula
    /// that was let go or has failed shows its source again.
    pub(crate) fn set(&self, at: TextAt, content: &str, places: Vec<Range<usize>>) {
        if places.is_empty() {
            self.0.borrow_mut().remove(&at);
            return;
        }
        let content = content.to_owned();
        let text = DrawnText { content, places };
        self.0.borrow_mut().insert(at, text);
    }

    pub(super) fn clear(&self) {
        *self.0.borrow_mut() = HashMap::new();
    }

    /// What a copy of `selection` takes, if it is more than what is selected. A double click selects a word within the
    /// source of a formula, which is not seen. So a copy that starts or ends in a drawn formula takes all of it.
    pub(crate) fn copy(&self, selection: &TextSelection) -> Option<String> {
        let mut selected = selection.texts().iter().filter(|text| text.is_selected());
        let first = selected.next()?;
        let last = selected.next_back().unwrap_or(first);
        let (start, end) = (first.range().start, last.range().end);
        let before = self.part(first, start, |place| place.start..start);
        let after = self.part(last, end, |place| end..place.end);
        let is_more = !before.is_empty() || !after.is_empty();
        is_more.then(|| [&before, selection.text(), &after].concat())
    }

    /// The `part` of the formula that has the offset `at` of `text` within it. Empty if none has.
    fn part(
        &self,
        text: &SelectedText,
        at: usize,
        part: impl Fn(&Range<usize>) -> Range<usize>,
    ) -> String {
        let texts = self.0.borrow();
        let drawn = place_of(text.path()).and_then(|(item, child)| {
            let cell = texts.get(&(item, child));
            cell.or_else(|| texts.get(&(item, None)))
        });
        let part = drawn.and_then(|drawn| {
            let next = drawn.places.partition_point(|place| place.end <= at);
            let place = drawn.places.get(next).filter(|place| place.start < at)?;
            drawn.content.get(part(place))
        });
        part.unwrap_or_default().to_owned()
    }
}

/// Which item the text at this `path` is in, and which child it is of what holds it. The path starts with the key of the
/// row, which ends with the number of the item. Rune names a child without a key by its number, as in `#2`.
fn place_of(path: &str) -> Option<(usize, Option<usize>)> {
    let (row, inner) = path.split_once('/').unwrap_or((path, ""));
    let item = row.rsplit('-').next()?.parse().ok()?;
    let child = inner.rsplit('#').next().and_then(|n| n.parse().ok());
    Some((item, child))
}
