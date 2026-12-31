use nagira_markdown::Level;

use super::*;
use crate::reading_items;

/// The items of `markdown`, one a line: the first line of what it shows, how deep it is, and its quotes. A quote that
/// goes on in the next item has a `+`.
fn shown(markdown: &str) -> Vec<String> {
    let items = reading_items(markdown);
    let line = |item: &Item| {
        let (text, depth) = match item {
            Item::Row(row) => (row.text.lines().next().unwrap_or("---"), row.depth),
            Item::Table(table) => (table.head[0].text.as_str(), table.depth),
        };
        let quotes = item.quotes().iter();
        let quotes = quotes.map(|(level, goes_on)| {
            let sign = if goes_on { "+" } else { "" };
            format!(" {level}{sign}")
        });
        format!("{text}: {depth},{}", quotes.collect::<String>())
    };
    items.iter().map(line).collect()
}

#[test]
fn a_quote_is_at_its_own_level() {
    for (markdown, expected) in [
        ("a\n", &["a: 0,"][..]),
        ("> a\n", &["a: 1, 0"]),
        ("> a\n>\n> b\n\nc\n", &["a: 1, 0+", "b: 1, 0", "c: 0,"]),
        (
            "> a\n> > b\n>\n> c\n",
            &["a: 1, 0+", "b: 2, 0+ 1", "c: 1, 0"],
        ),
        (
            "> a\n>\n> - b\n>   - c\n>\n> d\n",
            &["a: 1, 0+", "• b: 2, 0+", "• c: 3, 0+", "d: 1, 0"],
        ),
        (
            "- a\n\n  > b\n  >\n  > c\n- d\n",
            &["• a: 1,", "b: 2, 1+", "c: 2, 1", "• d: 1,"],
        ),
        (
            "> - a\n>\n>   > b\n>   > - c\n",
            &["• a: 2, 0+", "b: 3, 0+ 2+", "• c: 4, 0 2"],
        ),
        ("- > a\n- > b\n", &["• a: 2, 1", "• b: 2, 1"]),
    ] {
        assert_eq!(shown(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn all_kinds_of_blocks_are_in_the_quote() {
    let markdown = "> # h\n>\n> ```\n> code\n> ```\n>\n> - ```\n>   in item\n>   ```\n>\n> ---\n>\n> $$x$$\n>\n> | t |\n> |---|\n> | c |\n>\n> ![i](u)\n";
    assert_eq!(
        shown(markdown),
        [
            "h: 1, 0+",
            "code: 1, 0+",
            "•: 2, 0+",
            "in item: 2, 0+",
            "---: 1, 0+",
            "$$x$$: 1, 0+",
            "t: 1, 0+",
            "[image: i]: 1, 0",
        ]
    );
}

#[test]
fn quotes_with_a_blank_line_between_them_are_two() {
    assert_eq!(shown("> a\n\n> b"), ["a: 1, 0", "b: 1, 0"]);
    assert_eq!(shown("> > a\n>\n> > b"), ["a: 2, 0+ 1", "b: 2, 0 1"]);
}

#[test]
fn a_line_without_its_mark_is_still_in_the_quote() {
    assert_eq!(shown("> a\nb\n\nc"), ["a b: 1, 0", "c: 0,"]);
    assert_eq!(shown("> > a\n> b\nc"), ["a b c: 2, 0 1"]);
}

#[test]
fn a_quote_without_text_shows_nothing_to_read() {
    assert_eq!(shown(">\n\na\n"), ["a: 0,"]);
}

#[test]
fn levels_far_to_the_right_are_left_out() {
    let markdown = format!("{} a\n", ">".repeat(100));
    let items = reading_items(&markdown);
    let quotes = items[0].quotes();
    assert!(quotes.iter().map(|(level, _)| level).eq(0..64));
    let levels = [Level::Quote; 100];
    assert_eq!(Quotes::of(&levels), quotes);
    assert_eq!(quotes.depth(), 64);
    let on = quotes.above(quotes, usize::MAX);
    assert!(on.iter().all(|(_, goes_on)| goes_on));
}

#[test]
fn only_shared_quotes_go_on() {
    let two = Quotes::of(&[Level::Quote; 2]);
    let goes_on = |shared| {
        let quotes = two.above(two, shared).iter();
        quotes.map(|(_, goes_on)| goes_on).collect::<Vec<_>>()
    };
    assert_eq!(goes_on(0), [false, false]);
    assert_eq!(goes_on(1), [true, false]);
    assert_eq!(goes_on(2), [true, true]);
    assert_eq!(two.outermost(1), Quotes::of(&[Level::Quote]));
    assert_eq!(two.outermost(0), Quotes::default());
}

#[test]
fn no_quote_goes_on_that_the_item_below_is_not_in() {
    let two = Quotes::of(&[Level::Quote; 2]);
    let one = Quotes::of(&[Level::Quote]);
    let all = two.above(two, 2);
    assert_eq!(all.up_to(two), all);
    assert_eq!(all.up_to(one), two.above(two, 1));
    assert_eq!(all.up_to(Quotes::default()), two);
}
