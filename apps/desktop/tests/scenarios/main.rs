//! Scenario tests: the app itself opens a file without a window, gets clicks and keys, and saves. Each folder in
//! `tests/fixtures/scenarios/` is one, with the file before, the steps, and the exact file that is expected.

// A release build takes no script and would open a window.
#![cfg(debug_assertions)]

#[path = "../../../../crates/core/tests/common/folder.rs"]
mod folder;
mod pictures;
mod run;
mod screen;

use std::collections::BTreeSet;
use std::fs;

use run::{Mode, Scenario, errors, folder_of, mode_of, run, scenarios_folder, undone};
use screen::{code, cut, overlaps};

/// Makes a test for each scenario. The folder has the same name, with hyphens.
macro_rules! scenarios {
    ($($name:ident)*) => {
        const NAMES: &[&str] = &[$(stringify!($name)),*];
        $(
            #[test]
            fn $name() {
                check(stringify!($name));
            }
        )*
    };
}

scenarios! {
    text_typed
    formula_typed
    formula_fraction
    formula_in_line
    formula_deleted
    money
    formula_emptied
    formula_tex_line
    formula_in_cell
    chemistry
    backslash
    escape_deleted
    space_before_break
    bold_with_bom
    list_with_crlf
    pipe_in_cell
    text_above_table
    code_fence
    task_box
    blocks_replaced
    link_with_other_text
    diagram_drawn
    diagram_deleted
    diagram_broken
    box_selected
    box_added
    box_plus
    flowchart_begun
    box_deleted
    box_text
    box_text_crlf
    arrow_text
    flowchart_keys
    subgraph_direction
    box_lines
    box_long_text
    large_flowchart
    box_undone
    chart_with_odd_line
    quote_edited
    quote_read
}

/// Runs the scenario, and checks the file that it saves and what is on the screen. Then runs it again, and undoes all of it. Neither run may tell
/// of an error.
fn check(name: &str) {
    let Scenario {
        before,
        after,
        steps,
        ends,
        allow,
    } = Scenario::read(name);
    let done = run(&before, &steps);
    assert_eq!(errors(&done.log), [""; 0], "{name}: errors");
    assert_eq!(
        mode_of(&done.tree),
        Some(ends),
        "{name}: the mode at the end"
    );
    assert_same(name, "saved", &done.saved, &after);
    assert_eq!(overlaps(&done.tree), [""; 0], "{name}: overlaps");
    assert_eq!(cut(&done.tree), [""; 0], "{name}: cut off");
    if ends == Mode::Edit {
        assert_eq!(code(&done.tree, &allow), [""; 0], "{name}: code is seen");
    }
    let undone = run(&before, &undone(&steps, ends));
    assert_eq!(errors(&undone.log), [""; 0], "{name}: errors while undoing");
    assert_same(name, "after all is undone", &undone.saved, &before);
}

/// Both files are shown with escapes, so that line breaks and spaces are seen.
fn assert_same(name: &str, what: &str, found: &[u8], expected: &[u8]) {
    assert!(
        found == expected,
        "{name}: wrong bytes {what}\n   found: {}\nexpected: {}",
        found.escape_ascii(),
        expected.escape_ascii()
    );
}

#[test]
fn every_folder_is_a_test() {
    let entries = fs::read_dir(scenarios_folder()).expect("the scenarios");
    let folders: BTreeSet<_> = entries
        .map(|entry| entry.expect("an entry").path())
        .collect();
    let listed: BTreeSet<_> = NAMES.iter().map(|name| folder_of(name)).collect();
    assert_eq!(folders, listed);
    for name in NAMES {
        let scenario = Scenario::read(name);
        // Else it would pass when its steps do nothing.
        assert!(
            scenario.before != scenario.after,
            "{name}: `before.md` and `after.md` are the same"
        );
    }
}
