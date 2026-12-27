//! Links with formulas in or beside them.

use super::*;

#[test]
fn a_link_beside_a_formula_changes_its_signs() {
    let linked = |marked: &str, label: &str, address: &str| {
        let (start, end) = (marked.find('«'), marked.find('»'));
        let (start, end) = (start.expect("«"), end.expect("»") - "«".len());
        let text = marked.replace(['«', '»'], "");
        let range = ByteRange::new(start as u32, end as u32);
        let made = set_link(&text, LineEnding::Lf, &split(&text), range, label, address)?;
        made.edited.made.apply(&text)
    };
    let is = |marked, label, address, after: &str| {
        assert_eq!(
            linked(marked, label, address).as_deref(),
            Some(after),
            "{marked}"
        );
    };
    is("$x$ «a» $y$", "a", "u", "$x$ [a](u) $y$");
    is("$`x`$«a»$`y`$", "a", "u", "$`x`$[a](u)$`y`$");
    is("$x$ «a b» $y$", "$z$", "u", "$x$ [$z$](u) $y$");
    is("[«$x$ a»](u)s", "$x$ a", "", "$x$ as");
    is("[«$x$»](u)s and $y$", "", "", "$`x`$s and $y$");
}

#[test]
fn other_text_for_a_link_can_leave_a_formula_out() {
    let changed = |text: &str, label: &str, address: &str| {
        // As the form does with the caret in the link.
        let range = ByteRange::new(2, 2);
        let made = set_link(text, LineEnding::Lf, &split(text), range, label, address)?;
        made.edited.made.apply(text)
    };
    let is = |text, label: String, address, after: &str| {
        assert_eq!(
            changed(text, &label, address).as_deref(),
            Some(after),
            "{text}"
        );
    };
    is("[see $x$](u) $y$", "here".into(), "u", "[here](u) $y$");
    is("[see $x$](u) $y$", "here".into(), "v", "[here](v) $y$");
    is("[see $x$](u) $y$", "here".into(), "", "here $y$");
    is(
        "[a $x$ b $$x$$](u) $x$",
        format!("c {IMAGE}"),
        "v",
        "[c $$x$$](v) $x$",
    );
    is(
        "[a $x$ b $$x$$](u) $x$",
        format!("a {IMAGE} c"),
        "v",
        "[a $x$ c](v) $x$",
    );
}

#[test]
fn a_link_right_below_a_table_with_a_formula_is_made() {
    let table = "| a |\n|---|\n| $y$ |\n\n";
    let start = table.len() as u32;
    let text = format!("{table}see $x$");
    let linked = |end: u32| {
        let range = ByteRange::new(start, end);
        let made = set_link(&text, LineEnding::Lf, &split(&text), range, "see", "u")?;
        made.edited.made.apply(&text)
    };
    assert_eq!(linked(start + 3), Some(format!("{table}[see](u) $x$")));
    assert_eq!(linked(start), Some(format!("{table}[see](u)see $x$")));
}

#[test]
fn a_formula_in_a_label_leaves_the_link() {
    let types = |before: &str, new: &str, after: &str| {
        types(
            &format!("{before}\n\n[$x$]: u"),
            new,
            &format!("{after}\n\n[$x$]: u"),
        );
    };
    types("see [$x$|]", "z", "see [$x$]z|");
    types("see [$x$|][] b", "z", "see [$x$][]z| b");
    types("see [$`x`$|] b", "z", "see [$`x`$z|] b");
    types("see [$x$|] b", " ", "see [$x$] | b");
    types("see [|$x$] b", "z", "see z|[$x$] b");
    types("see |[$x$] b", "z", "see z|[$x$] b");
    deletes("a [|$x$] c\n\n[$x$]: u", "$x$", "a | c\n\n[$x$]: u");
    let text = "a b [$x$] c\n\n[$x$]: u";
    let bold = set_format(text, &split(text), ByteRange::new(2, 8), Format::Strong);
    let bold = bold.and_then(|made| made.edited.made.apply(text));
    assert_eq!(bold.as_deref(), Some("a **b [$x$]** c\n\n[$x$]: u"));
    let link = |label| {
        let range = ByteRange::new(5, 8);
        let made = set_link(text, LineEnding::Lf, &split(text), range, label, "v")?;
        made.edited.made.apply(text)
    };
    assert_eq!(link("v").as_deref(), Some("a b [v][$x$] c\n\n[$x$]: u"));
    assert_eq!(link(IMAGE), None);
}

#[test]
fn a_formula_that_becomes_a_label_stays_one_when_others_change() {
    check(
        "see |[$x$] $`a`$ $`b`$\n\n[$x$]: u",
        |page| assert!(page.put("`[v]")),
        "see `[v]|[$x$] $``a``$ $``b``$\n\n[$x$]: u",
    );
}

#[test]
fn other_text_for_a_link_that_is_its_own_label_keeps_the_formulas() {
    let changed = |text: &str, label: &str| {
        let range = ByteRange::new(1, 1);
        let made = set_link(text, LineEnding::Lf, &split(text), range, label, "u")?;
        made.edited.made.apply(text)
    };
    let is = |text: &str, label: &str, after: &str| {
        let label = label.replace('@', IMAGE);
        assert_eq!(changed(text, &label).as_deref(), Some(after), "{text}");
    };
    let end = "\n\n[a $x$]: u";
    is(
        &format!("[a $x$] $`x`${end}"),
        "b @",
        &format!("[b $x$][a $x$] $`x`${end}"),
    );
    is(
        &format!("[a $x$][]{end}"),
        "a @ c",
        &format!("[a $x$ c][a $x$]{end}"),
    );
    let end = "\n\n[$x$ b $`y`$]: u";
    is(
        &format!("[$x$ b $`y`$] $z${end}"),
        "@ c",
        &format!("[$x$ c][$x$ b $`y`$] $z${end}"),
    );
    let text = format!("][$x$ b $`y`$]{end}");
    let range = ByteRange::new(2, 2);
    let label = format!("n{IMAGE} b {IMAGE}");
    let made = set_link(&text, LineEnding::Lf, &split(&text), range, &label, "u");
    assert_eq!(
        made.and_then(|made| made.edited.made.apply(&text)),
        Some(format!("][n$`x`$ b $`y`$][$x$ b $`y`$]{end}"))
    );
    // The formula in the text needs other signs, and the label keeps its own.
    is(
        &format!("[$x$ b $`y`$]{end}"),
        "@s b @",
        &format!("[$`x`$s b $`y`$][$x$ b $`y`$]{end}"),
    );
}

#[test]
fn a_link_over_lines_of_a_quote_that_is_its_own_label_stays_a_link() {
    let end = "\n\n[a $x$]: u";
    for source in ["> [a\n> $x$]", ">> [a\r\n>> $x$]", "> [a\n$x$]"] {
        let text = format!("{source} b{end}");
        let at = source.find('a').expect("a letter") as u32;
        let changed = |label: &str, address: &str| {
            let range = ByteRange::new(at, at);
            let made = set_link(&text, LineEnding::Lf, &split(&text), range, label, address)?;
            made.edited.made.apply(&text)
        };
        let other = source.replacen('[', "[q][", 1);
        assert_eq!(changed("q", "u"), Some(format!("{other} b{end}")));
        let off = source.replace(['[', ']'], "");
        let label = format!("a {IMAGE}");
        assert_eq!(changed(&label, ""), Some(format!("{off} b{end}")));
        types(
            &text.replacen(']', "|]", 1),
            " s",
            &text.replacen("] b", "] s| b", 1),
        );
    }
}

#[test]
fn a_link_makes_no_formula_of_the_text_it_is_put_on() {
    let text = "$$\"$]$";
    let link = |label| {
        let made = set_link(
            text,
            LineEnding::Lf,
            &split(text),
            ByteRange::new(1, 6),
            label,
            "u",
        );
        made.and_then(|made| made.edited.made.apply(text))
    };
    let shown = ["$\"", IMAGE].concat();
    let after = link(&shown);
    assert_ne!(after.as_deref(), Some("$[$\"$]$](u)"));
}

#[test]
fn a_link_above_a_definition_with_dollars_is_made() {
    let text = "b $x$ c\n\n[b]: <$v$>";
    let made = set_link(
        text,
        LineEnding::Lf,
        &split(text),
        ByteRange::new(6, 9),
        "c",
        "u",
    );
    let after = made.and_then(|made| made.edited.made.apply(text));
    assert_eq!(after.as_deref(), Some("b $x$ [c](u)\n\n[b]: <$v$>"));
}

#[test]
fn a_label_with_a_formula_keeps_its_bytes() {
    let end = "\n\n[$x$]: u\n[$`x`$]: u\n[*a* $x$]: u";
    let types = |before: &str, new: &str, after: &str| {
        types(&[before, end].concat(), new, &[after, end].concat());
    };
    // A formula beside it gets other signs, and that of the link does not.
    types("[$x$]$y$|", "s", "[$x$]$`y`$s|");
    types("|see [$x$] $y$", "`", "`|see [$x$] $y$");
    types("a ``| [$`x`$] $`y`$", "b", "a ``b| [$`x`$] $`y`$");
    // The text of a link with another label is no label.
    types("[$y$| b][$x$]", "s", "[$`y`$s| b][$x$]");
    types("[t][$x$]| $y$", "s", "[t][$x$]s| $y$");
    // A dollar sign that is typed makes nothing with one in a label.
    types("a $5| [$x$] b", "$", "a $5$| [$x$] b");
    // Text within the link makes another label of it, as of any link.
    types("[*a|* $x$]", "b", "[*ab|* $x$]");
    let text = ["b [$x$] c", end].concat();
    let made = set_format(&text, &split(&text), ByteRange::new(2, 7), Format::Strong);
    let after = made.and_then(|made| made.edited.made.apply(&text));
    assert_eq!(after, Some(["b **[$x$]** c", end].concat()));
}

#[test]
fn brackets_around_a_link_with_a_formula_stay_text() {
    let end = "\n\n[$x$]: u\n[b]: v";
    let types = |before: &str, after: &str| {
        types(&[before, end].concat(), "s", &[after, end].concat());
    };
    types("[a [$x$]](u|v) c", "[a [$x$]](us|v) c");
    types("[[$x$]|](u) c", "[[$x$]s|](u) c");
    types("[[$x$]]|(u) c", "[[$x$]]s|(u) c");
    types("[c] [[$x$] $5|](u)", "[c] [[$x$] $5s|](u)");
    deletes(
        &["[[$x$]](u|v) c", end].concat(),
        "v",
        &["[[$x$]](u|) c", end].concat(),
    );
    deletes(
        &["[[$x$]][|b] c", end].concat(),
        "b",
        &["[[$x$]]| c", end].concat(),
    );
}

#[test]
fn a_sign_behind_a_backslash_beside_a_link_does_not_go_into_it() {
    let end = "\n\n[$x$]: u\n[b]: v";
    for link in ["[$x$]", "[b]"] {
        let before = [link, "|`", end].concat();
        types(&before, "\\`", &[link, "`|\\`", end].concat());
    }
}

#[test]
fn a_format_that_would_make_a_link_of_brackets_is_not_taken_off() {
    let text = "[$x$]**[x](u)**\n\n[x]: u\n[$x$]: u";
    let (split, range) = (split(text), ByteRange::new(4, 9));
    assert!(!format_state(text, &split, range, Format::Strong).can_apply);
    assert_eq!(set_format(text, &split, range, Format::Strong), None);
}

#[test]
fn a_link_is_not_made_around_one_that_comes_with_it() {
    let text = "b [a [$x$]](u)\n\n[$x$]: u\n[a $x$]: u";
    let range = ByteRange::new(0, 8);
    let made = set_link(text, LineEnding::Lf, &split(text), range, "b [a $x$", "v");
    let after = made.and_then(|made| made.edited.made.apply(text));
    assert_ne!(
        after.as_deref().and_then(|text| text.lines().next()),
        Some("[b [a $x$]](v)(u)")
    );
}
