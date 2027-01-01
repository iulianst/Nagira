//! An input method that chooses another place while text is composed, in random documents.

use proptest::prelude::*;
use rune::{Ime, Key, Runtime};

use super::tests::{commit, compose, undo};
use crate::State;
use crate::documents::nested;
use crate::page::keys::tests::{press_with, shift};
use crate::page::tests::{open_at, page, text};
use crate::tests::helpers::settle;

fn go(rt: &mut Runtime<State>, place: &std::ops::Range<usize>) {
    rt.ime(Ime::Select(place.clone()));
    settle(rt);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// The text goes where it would if the place was chosen first.
    #[test]
    fn a_composition_that_is_moved_goes_to_its_new_place(
        source in nested(),
        at in 0..200_usize,
        selects in 0..5_usize,
        places in (any::<prop::sample::Index>(), any::<prop::sample::Index>()),
    ) {
        let start = || {
            let mut rt = open_at(&source, (at % (source.len() + 1)) as u32);
            for _ in 0..selects {
                press_with(&mut rt, Key::Right, shift());
            }
            rt
        };
        let mut late = start();
        let own = page(&late);
        // Several blocks, and what is drawn, go when the composition starts.
        prop_assume!(own.selected.is_none() && own.own_drawn().is_none());
        prop_assume!(!own.is_formula_open());
        let shown = &own.active.edit.text;
        let bounds: Vec<_> = (0..=shown.len()).filter(|at| shown.is_char_boundary(*at)).collect();
        let (one, other) = (*places.0.get(&bounds), *places.1.get(&bounds));
        let place = one.min(other)..one.max(other);

        compose(&mut late, "に");
        go(&mut late, &place);
        commit(&mut late, "日");
        let mut early = start();
        go(&mut early, &place);
        compose(&mut early, "に");
        commit(&mut early, "日");
        prop_assert_eq!(text(&late), text(&early), "{:?}", place);
        undo(&mut late);
        prop_assert_eq!(text(&late), &source);
    }
}
