//! However the page changes, the cache comes to rest once it stands still.

use proptest::prelude::*;

use super::*;

const NAMES: [&str; 12] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];

#[derive(Clone, Debug)]
enum Step {
    /// Shows `count` formulas from `first` on.
    Scroll {
        first: usize,
        count: usize,
    },
    /// Makes each picture as many times smaller.
    Zoom(usize),
    Color(bool),
    Arrive,
}

/// The page that a person looks at.
struct Page {
    sizes: Vec<usize>,
    first: usize,
    count: usize,
    divisor: usize,
    is_dark: bool,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0_usize..12, 0_usize..=7).prop_map(|(first, count)| Step::Scroll { first, count }),
        1 => (1_usize..=4).prop_map(Step::Zoom),
        1 => any::<bool>().prop_map(Step::Color),
        4 => Just(Step::Arrive),
    ]
}

impl Page {
    fn rows(&self) -> impl Iterator<Item = (Key, Look)> {
        let shown = NAMES
            .iter()
            .zip(&self.sizes)
            .skip(self.first)
            .take(self.count);
        shown.map(|(name, size)| {
            let ink = if self.is_dark { LIGHT } else { DARK };
            (key(name), look_in(size.div_ceil(self.divisor), ink))
        })
    }

    fn build(&self, t: &Trial) {
        t.formulas.page_is_built();
        self.build_rows(t);
    }

    /// A row that is there already is built again too, which changes nothing.
    fn build_rows(&self, t: &Trial) {
        for (key, look) in self.rows() {
            t.formulas.get(&key, look);
        }
    }

    fn change(&mut self, step: &Step, t: &mut Trial) {
        match *step {
            Step::Scroll { first, count } => {
                (self.first, self.count) = (first, count);
                if t.formulas.is_crowded {
                    self.build(t);
                } else {
                    self.build_rows(t);
                }
                return;
            }
            Step::Zoom(divisor) => self.divisor = divisor,
            Step::Color(is_dark) => self.is_dark = is_dark,
            Step::Arrive => {
                if t.is_asking() {
                    t.ends();
                }
                if !t.formulas.take_arrived() {
                    return;
                }
            }
        }
        self.build(t);
    }

    /// Each formula in view has its picture, or the others leave no room for it.
    fn check(&self, t: &Trial) {
        let entries = t.formulas.entries.borrow();
        let near: usize = self.rows().map(|(key, _)| entries[&key].bytes()).sum();
        for (key, look) in self.rows() {
            let entry = &entries[&key];
            match &entry.drawing {
                Drawing::Ready(drawn, _) => assert_eq!(*drawn, look),
                Drawing::NoRoom(drawn, bytes, _) => {
                    assert_eq!(*drawn, look);
                    assert!(near - entry.bytes() + bytes > NEAR_BYTES);
                }
                Drawing::None => panic!("it is not drawn"),
            }
        }
    }
}

fn check_memory(t: &Trial) {
    let entries = t.formulas.entries.borrow();
    let built = t.formulas.built.get();
    let near = entries.values().filter(|entry| entry.used == built);
    assert!(near.map(Entry::bytes).sum::<usize>() <= NEAR_BYTES);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn a_page_that_stands_still_comes_to_rest(
        sizes in prop::collection::vec(1_usize..=80, NAMES.len()),
        steps in prop::collection::vec(step(), 500),
    ) {
        let mut t = trial();
        let mut page = Page { sizes, first: 0, count: 7, divisor: 1, is_dark: false };
        page.build(&t);
        for step in &steps {
            page.change(step, &mut t);
            check_memory(&t);
        }
        let drawn = t.settle_with(|t| page.build(t));
        prop_assert!(drawn <= 100, "{} were drawn", drawn);
        page.check(&t);
        check_memory(&t);
        prop_assert_eq!(t.waiting(), 0);
    }
}
