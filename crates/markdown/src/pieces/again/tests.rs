use super::*;

/// Puts `new` in place of the first `old` in `text`, and checks that the pieces brought up to date
/// are those of the text split afresh.
fn edit(text: &str, old: &str, new: &str) -> (String, Resplit) {
    let start = text.find(old).expect("the text has it") as u32;
    replace(text, start, start + old.len() as u32, new)
}

fn replace(text: &str, start: u32, end: u32, new: &str) -> (String, Resplit) {
    let made = Replacement {
        range: ByteRange::new(start, end),
        text: new.to_owned(),
    };
    let after = made.apply(text).expect("the range fits");
    let before = split(text);
    let mut again = before.clone();
    let resplit = again.update(&after, &made);
    assert_eq!(again, split(&after), "{text:?} to {after:?}");
    let kept = before.pieces.len() - resplit.removed.len();
    assert_eq!(kept + resplit.added, again.pieces.len());
    (after, resplit)
}

#[test]
fn typing_in_a_paragraph_changes_one_piece() {
    let text = (0..100).map(|at| format!("text {at}.\n\n"));
    let text = text.collect::<Vec<_>>().concat();
    let (_, resplit) = edit(&text, "50.", "50, x.");
    assert_eq!(resplit.removed, 50..51);
    assert_eq!(resplit.added, 1);
    assert!(!resplit.definitions_changed);
}

#[test]
fn a_fence_typed_above_changes_everything_below() {
    let text = "a\n\nb\n\nc\n\nd\n\ne\n\nf\n\ng\n";
    let (after, resplit) = replace(text, 0, 0, "```\n");
    assert_eq!(resplit.removed, 0..7);
    assert_eq!(resplit.added, 1);
    let (back, resplit) = replace(&after, 0, 4, "");
    assert_eq!(back, text);
    assert_eq!(resplit.added, 7);
}

#[test]
fn a_block_is_read_with_the_lines_before_it() {
    edit("a\n\n123. a\n\n     b\n", "b", "bc");
    edit("a\n\n[a]: x\n<b>\ntext\n", "text", "texts");
    edit("para\n\n# head\n", "# ", "");
}

#[test]
fn dashes_in_the_middle_are_not_front_matter() {
    let text = "a\n\nb\n\n---\nt: x\n---\n\nc\n";
    let (_, resplit) = edit(text, "x", "xy");
    assert!(resplit.removed.len() < 3);
}

#[test]
fn front_matter_can_be_typed_at_the_top() {
    let (typed, _) = replace("t: x\n---\n\nbody\n\nmore\n", 0, 0, "---\n");
    assert_eq!(split(&typed).front, Front::Closed(13));
    replace(&typed, 0, 1, "");
}

#[test]
fn front_matter_can_be_closed_far_from_its_start() {
    for fence in ["---", "+++"] {
        let text = format!("{fence}\nt: x = y\n\na\n\nb\n\nc\n\nd\n\n");
        let end = text.len() as u32;
        let (after, _) = replace(&text, end, end, fence);
        assert_eq!(split(&after).pieces.len(), 1);
    }
    let long = format!("---\n{}---\n\na\n\nb\n", "t: x\n".repeat(100));
    edit(&long, "b\n", "bc\n");
    edit(&long, "---\n\na", "--\n\na");
    let (_, resplit) = edit(&long, "a\n", "x\n");
    assert_eq!(resplit.added, 1);
}

#[test]
fn a_changed_definition_is_reported() {
    let text = "[l]\n\nmiddle\n\n[l]: x\n";
    let (_, resplit) = edit(text, "x", "y");
    assert!(resplit.definitions_changed);
    let (_, resplit) = edit(text, "middle", "in the middle");
    assert!(!resplit.definitions_changed, "it only moved");
    let (_, resplit) = edit("[l]\n\nl]: x\n", "l]: x", "[l]: x");
    assert!(resplit.definitions_changed);
}

#[test]
fn a_text_can_become_empty_and_be_typed_in_again() {
    let (empty, resplit) = edit("a\n\nb", "a\n\nb", "");
    assert_eq!((resplit.removed, resplit.added), (0..2, 0));
    let (_, resplit) = replace(&empty, 0, 0, "x");
    assert_eq!((resplit.removed, resplit.added), (0..0, 1));
}
