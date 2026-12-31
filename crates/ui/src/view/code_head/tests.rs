//! Headless tests of the line at the top of code, in Read mode.

use rune::{ElementInfo, PaintCommand, Runtime};

use super::*;
use crate::tests::helpers::{centre, copying_runtime, drag, env, primary, settle, state_of};
use crate::{State, view};

/// The line of a block of code, and what is around it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Head {
    /// What the tag shows, and where it is.
    pub(crate) tag: Option<(String, [f32; 4])>,
    pub(crate) copy: [f32; 4],
    pub(crate) card: [f32; 4],
}

/// The lines that are built, from top to bottom.
pub(crate) fn heads(rt: &Runtime<State>) -> Vec<Head> {
    let elements = rt.elements();
    let is_in = |mut at: usize, outer: usize| {
        while let Some(parent) = elements[at].parent.filter(|_| at != outer) {
            at = parent;
        }
        at == outer
    };
    let has_key = |e: &ElementInfo, start: &str| {
        let key = e.key.as_deref();
        key.is_some_and(|key| key.starts_with(start))
    };
    let within = |outer: usize, is_it: &dyn Fn(&ElementInfo) -> bool| {
        (0..elements.len()).find(|&at| at != outer && is_in(at, outer) && is_it(&elements[at]))
    };
    let cards = (0..elements.len()).filter(|&at| elements[at].role == "code");
    let head = |card: usize| {
        let copy = within(card, &|e| has_key(e, "copy-"))?;
        let tag = within(card, &|e| has_key(e, "tag-")).map(|tag| {
            let text = within(tag, &|e| e.text.is_some()).expect("the text of a tag");
            let text = elements[text].text.clone();
            (text.unwrap_or_default(), elements[tag].rect)
        });
        Some(Head {
            tag,
            copy: elements[copy].rect,
            card: elements[card].rect,
        })
    };
    cards.filter_map(head).collect()
}

/// What the tags show, or `None` for code without one.
pub(crate) fn tags(rt: &Runtime<State>) -> Vec<Option<String>> {
    let heads = heads(rt).into_iter();
    heads.map(|head| head.tag.map(|(shown, _)| shown)).collect()
}

/// Each kind of code with what its tag shows.
pub(crate) fn kinds() -> Vec<(String, Option<String>)> {
    let long = "a".repeat(300);
    let fenced = |markdown: &str, tag: &str| (markdown.to_owned(), Some(tag.to_owned()));
    let plain = |markdown: &str| (markdown.to_owned(), None);
    vec![
        fenced("```rs\nx\n```\n", "rs"),
        fenced("```\nx\n```\n", "<>"),
        fenced("``` {1,3}\nx\n```\n", "<>"),
        fenced("```c\\+\\+\nx\n```\n", "c"),
        fenced("~~~  js title=\"a\"\r\nx\r\n~~~\r\n", "js"),
        fenced("> ```rust\n> x\n> ```\n", "rust"),
        fenced("- a\n\n  ```rust\n  x\n  ```\n", "rust"),
        fenced("- ```\n  x\n  ```\n", "<>"),
        fenced("```rust\n```\n", "rust"),
        fenced("```rust", "rust"),
        (
            format!("```{long}\nx\n```\n"),
            Some(format!("{}…", &long[..64])),
        ),
        (
            format!("> > - ```{long}\n> >   x\n> >   ```\n"),
            Some(format!("{}…", &long[..64])),
        ),
        fenced("```mermaid\ngraph LR\n???\n```\n", "mermaid"),
        fenced("```math\n\\frac{a}{\n```\n", "math"),
        plain("    x\n"),
        plain("<div>\n"),
        plain("---\na: 1\n---\n"),
    ]
}

/// Checks that the tag and the icon of `head` are in the line at the top of the card, and leave each other room.
pub(crate) fn check_places(head: &Head, scale: f32, what: &str) {
    let ([left, top, width, height], card) = (head.copy, head.card);
    let line = 28.0 * scale;
    let is_near = |a: f32, b: f32| (a - b).abs() < 0.51;
    assert!(is_near(width, 44.0) && is_near(height, line), "{what}");
    assert!(is_near(top, card[1]), "{what}: {head:?}");
    assert!(is_near(left + width, card[0] + card[2]), "{what}: {head:?}");
    if let Some((_, tag)) = head.tag {
        assert!(is_near(tag[0], card[0]), "{what}: {head:?}");
        assert!(
            tag[2] > CODE_PAD_X + 4.0 && tag[0] + tag[2] <= left,
            "{what}: {head:?}"
        );
        assert!(is_near(tag[1], top) && is_near(tag[3], line), "{what}");
    }
}

#[test]
fn the_line_has_the_tag_and_the_icon() {
    for (markdown, tag) in kinds() {
        for width in [900.0, 360.0] {
            for (is_dark, steps) in [(false, 0), (true, 0), (false, 10), (false, -5)] {
                let mut s = state_of(&markdown);
                s.panel_open = false;
                s.font_steps = steps;
                let scale = s.font_scale();
                let mut rt = Runtime::new(s, view, (width, 900.0), env());
                rt.set_system_dark(is_dark);
                settle(&mut rt);
                let what = format!("{markdown:?} at {width}, {steps}");
                let heads = heads(&rt);
                assert_eq!(heads.len(), 1, "{what}");
                let shown = heads[0].tag.as_ref().map(|(shown, _)| shown);
                assert_eq!(shown, tag.as_ref(), "{what}");
                check_places(&heads[0], scale.max(1.0), &what);
                // The code has room for a line below it, also when it is empty.
                let least = 28.0 * scale.max(1.0) + code_font(scale).line_height;
                assert!(heads[0].card[3] >= least, "{what}: {heads:?}");
            }
        }
    }
}

#[test]
fn the_code_starts_right_below_the_line() {
    let rt = copying_runtime("```rs\nx\n```\n").0;
    let elements = rt.elements();
    let code = elements.iter().find(|e| e.text.as_deref() == Some("x"));
    let [_, top, _, height] = code.expect("the code").rect;
    let head = &heads(&rt)[0];
    assert!((top - (head.copy[1] + head.copy[3])).abs() < 0.51);
    assert!(top + height < head.card[1] + head.card[3]);
}

#[test]
fn a_selection_leaves_the_line_out() {
    let markdown = "Above.\n\n```rust\nlet a;\n```\n\nBelow.\n";
    let (mut rt, board) = copying_runtime(markdown);
    rt.key(primary('a'));
    settle(&mut rt);
    let all = "Above.\nlet a;\nBelow.";
    assert_eq!(rt.selected_text().as_deref(), Some(all));
    rt.key(primary('c'));
    settle(&mut rt);
    let copied = board.content().expect("a copy");
    assert_eq!(copied.text(), all);
    assert!(!copied.html().expect("formats").contains("rust"));

    let place = |rt: &Runtime<State>, shown: &str| {
        let elements = rt.elements();
        let found = elements.iter().find(|e| e.text.as_deref() == Some(shown));
        found.expect(shown).rect
    };
    let below = place(&rt, "Below.");
    let end = (below[0] + below[2], centre(below).1);
    let head = heads(&rt).remove(0);
    let tag = head.tag.expect("a tag").1;
    let above = place(&rt, "Above.");
    let start = (above[0] + 0.5, centre(above).1);
    for (from, to) in [
        (start, end),
        (start, centre(tag)),
        (start, centre(head.copy)),
        (centre(tag), end),
        (centre(head.copy), end),
    ] {
        drag(&mut rt, from, to);
        let selected = rt.selected_text().unwrap_or_default();
        assert!(!selected.contains("rust"), "{selected:?} from {from:?}");
        assert!(!selected.contains('<'), "{selected:?} from {from:?}");
    }
}

#[test]
fn a_screen_reader_hears_the_language_and_the_button() {
    for (info, language) in [("rust", Some("rust")), ("", None)] {
        let rt = copying_runtime(&format!("```{info}\nx\n```")).0;
        let tree = rt.accessibility_tree();
        let nodes = || tree.nodes.iter().map(|(_, node)| node);
        let named = |name: &str| {
            let mut found = nodes().filter(|node| node.label() == Some(name));
            let node = found.next();
            assert!(found.next().is_none(), "{name} is there twice");
            node.unwrap_or_else(|| panic!("no {name}"))
        };
        assert_eq!(named("Language of the code").description(), language);
        assert_eq!(named("Copy code").role(), rune::a11y::Role::Button);
        let is_sign = |text: Option<&str>| text == Some("<>");
        assert!(!nodes().any(|node| is_sign(node.label()) || is_sign(node.value())));
    }
}

#[test]
fn the_ring_of_the_focused_icon_is_whole() {
    let mut rt = copying_runtime("```rs\nx\n```\n").0;
    rt.update(|_, tx| tx.focus("copy-0", true));
    settle(&mut rt);
    let snapshot = rt.frame_snapshot(0.0).snapshot;
    let rings = snapshot
        .commands
        .iter()
        .filter_map(|command| match command {
            PaintCommand::Outline {
                shape,
                width,
                offset,
                ..
            } => Some((shape.rect, width + offset)),
            _ => None,
        });
    let rings: Vec<([f32; 4], f32)> = rings.collect();
    // The icon is at the corner of the card, which cuts off all that is not within its border.
    assert_eq!(rings, [(heads(&rt)[0].copy, -BORDER_WIDTH)]);
}
