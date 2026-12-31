//! Links that a command makes, changes and takes off.

#[path = "common/marked.rs"]
mod marked;

use marked::{check, selected};
use nagira_core::newline::dominant;
use nagira_markdown::edit::{IMAGE, LinkParts, link_at, set_link};
use nagira_markdown::split;

/// Checks the command in each line ending.
fn links(before: &str, label: &str, address: &str, after: &str) {
    check(before, Some(after), |text, range| {
        set_link(text, dominant(text), &split(text), range, label, address)
    });
}

fn stays(before: &str, label: &str, address: &str) {
    check(before, None, |text, range| {
        set_link(text, dominant(text), &split(text), range, label, address)
    });
}

fn parts(marked: &str) -> Option<LinkParts> {
    let (text, range) = selected(marked);
    link_at(&text, &split(&text), range)
}

/// What the form shows where no link is.
fn plain(text: &str) -> LinkParts {
    LinkParts {
        text: text.to_owned(),
        address: String::new(),
        is_link: false,
        has_own_address: true,
    }
}

fn link(text: &str, address: &str, has_own_address: bool) -> LinkParts {
    LinkParts {
        text: text.to_owned(),
        address: address.to_owned(),
        is_link: true,
        has_own_address,
    }
}

#[test]
fn the_form_takes_the_selection_the_word_or_the_link() {
    assert_eq!(parts("a «b c» d"), Some(plain("b c")));
    assert_eq!(parts("a« b »c"), Some(plain("b")));
    assert_eq!(parts("a b|c d"), Some(plain("bc")));
    assert_eq!(parts("«a **b** `c`\nd» e"), Some(plain("a b c d")));
    assert_eq!(parts("a `b |c` d"), None);
    assert_eq!(parts("a `b« c»` d"), Some(plain("b c")));
    for beside in ["a |b", "|", "a\n\n|\n\nb", "- |", "**a|**"] {
        assert_eq!(parts(beside), Some(plain("")), "{beside:?}");
    }
    for inside in ["[b| c](u \"t\")", "[|b c](u)", "[b c|](u)", "[b «c»](u)"] {
        assert_eq!(parts(inside), Some(link("b c", "u", true)), "{inside:?}");
    }
    assert_eq!(parts("[b|c]\n\n[bc]: u"), Some(link("bc", "u", false)));
    assert_eq!(parts("[b|c][d]\n\n[d]: u"), Some(link("bc", "u", false)));
    assert_eq!(
        parts("<https|://a.b>"),
        Some(link("https://a.b", "https://a.b", true))
    );
    assert_eq!(parts("[|![d](u)](v)"), Some(link(IMAGE, "v", true)));
    // A selection that goes on past a link takes all of it.
    let more = LinkParts {
        is_link: false,
        ..link("a b c", "u", true)
    };
    assert_eq!(parts("«a [b» c](u)"), Some(more));
}

#[test]
fn some_places_have_no_link() {
    for text in [
        "```\na «b» c\n```",
        "«a\n\nb»",
        "| a«b» |\n|---|",
        "a« »b",
        "<p>«a»</p>",
    ] {
        assert_eq!(parts(text), None, "{text:?}");
        stays(text, "x", "u");
    }
}

#[test]
fn text_becomes_a_link() {
    links("a «b c» d", "b c", "u", "a [«b c»](u) d");
    links("a« b »c", "b", "u", "a [«b»](u) c");
    links("a b|c d", "bc", "u", "a [bc|](u) d");
    links("# «b»", "b", "u", "# [«b»](u)");
    links("> a «b\n> c» d", "b c", "u", "> a [«b\n> c»](u) d");
    links("«a **b** `c`»", "a b c", "u", "[«a **b** `c»`](u)");
    links("a «b» c", "x", "u", "a [«x»](u) c");
    links("«a\\*b&amp;»", "a*b&", "u", "[«a\\*b&amp;»](u)");
    links("«![d](u)»", IMAGE, "v", "[«![d](u)»](v)");
    links("«a [b](v) c»", "a b c", "u", "[«a b c»](u)");
    links("«[*a* b](v) c»", "a b c", "u", "[*«a* b c»](u)");
    stays("a «b» c", "b", "");
}

#[test]
fn a_link_is_put_in_where_no_word_is() {
    links("a |b", "x", "u", "a [x|](u)b");
    links("|", "x", "u", "[x|](u)");
    links("a\n\n|\n\nb", "x", "u", "a\n\n[x|](u)\n\nb");
    links("a\n|\nb", "x", "u", "a\n\n[x|](u)\n\nb");
    links("- |", "x", "u", "- [x|](u)");
    links("**a|**", "x", "u", "**a[x|](u)**");
    links("a |b", "", "u", "a [u|](u)b");
    stays("|", "x", "");
    stays("|", "x]", "u");
}

#[test]
fn formats_around_a_part_of_the_text_stay() {
    links("**a «b» c**", "b", "u", "**a [«b»](u) c**");
    links("**«b»**", "b", "u", "**[«b»](u)**");
    links("a `« b»`", " b", "u", "a [`« b»`](u)");
    links("**`«b»`**", "b", "u", "**[`«b»`](u)**");
    links("«a *b» c*", "a b", "u", "[«a *b»*](u) *c*");
    links("**a «b** c»", "b c", "u", "**a** [**«b** c»](u)");
    links("***a* «b** c»", "b c", "u", "***a*** [**«b** c»](u)");
    links(
        "**a *b «c* d** e»",
        "c d e",
        "u",
        "**a *b*** [***«c* d** e»](u)",
    );
}

#[test]
fn the_text_of_a_link_changes_only_where_it_has_to() {
    links("[a| b](u \"t\")", "a c", "u", "[a c|](u \"t\")");
    links("[a **b** c|](u)", "a d c", "u", "[a **d** c|](u)");
    links("[a **b**|](u)", "a bc", "u", "[a **bc|**](u)");
    links("[**a** b|](u)", "xa b", "u", "[**xa** b|](u)");
    links("[a &amp; b|](u)", "a & c", "u", "[a &amp; c|](u)");
    links("[a **b**|](u)", "a", "u", "[a|](u)");
    links("[a `b`|](u)", "a c", "u", "[a `c|`](u)");
    links("> [a\n> b|](u)", "a c", "u", "> [a\n> c|](u)");
    links(
        "[![d](v) a|](u)",
        &format!("{IMAGE} b"),
        "u",
        "[![d](v) b|](u)",
    );
    links("[a|](u)", "", "u", "[u|](u)");
    // Brackets in pairs work.
    links("[a|](u)", "a [b]", "u", "[a [b]|](u)");
    stays("[a|](u)", "a ]", "u");
    stays("[a|](u)", "[ a", "u");
    stays("[a|](u)", "a", "u");
    // Typing Markdown works here too.
    links("[a|](u)", "*b*", "u", "[*b|*](u)");
}

#[test]
fn the_address_of_a_link_changes_and_its_title_stays() {
    links("[a|](u \"t\")", "a", "v", "[a|](v \"t\")");
    links("[a|](<u> 't')", "a", "v", "[a|](<v> 't')");
    links("[a|]()", "a", "v", "[a|](v)");
    links("[a|](b(c)d)", "a", "v", "[a|](v)");
    links("> [a|](\n> u\n> (t))", "a", "v", "> [a|](\n> v\n> (t))");
    links("[a|](u)", "b", "v", "[b|](v)");
    links("[a|](u)", "a", "b c", "[a|](<b c>)");
    links("[a|](u)", "a", "b(c", "[a|](<b(c>)");
    links("[a|](u)", "a", "<b>", "[a|](<%3Cb%3E>)");
    links("[a|](u)", "a", " b\n ", "[a|](b)");
    links("[a|](u)", "a", "C:\\_b", "[a|](C:%5C_b)");
    links("[a|](u)", "a", "C:\\b", "[a|](C:\\b)");
    links("[a|](u)", "a", "?b&c=d", "[a|](?b&c=d)");
    links("[a|](u)", "a", "?b&amp;c", "[a|](?b&amp;amp;c)");
}

#[test]
fn a_link_with_a_label_keeps_its_definition() {
    let end = "\n\n[foo]: u\n";
    let with = |text: &str| text.to_owned() + end;
    links(&with("[foo|]"), "new", "u", &with("[new|][foo]"));
    links(&with("[foo|][]"), "new", "u", &with("[new|][foo]"));
    links(&with("[a|][foo]"), "new", "u", &with("[new|][foo]"));
    links(&with("[foo|]"), "new", "v", &with("[new|][foo]"));
    links(&with("[foo|]"), "foo", "", &with("foo|"));
    links(&with("[*a*|][foo]"), "a", "", &with("*a|*"));
    links(&with("[a|][foo]"), "b", "", &with("b|"));
    stays(&with("[foo|]"), "foo", "v");
}

#[test]
fn a_link_that_is_its_address_gets_a_text_of_its_own() {
    let before = "a <https://a.b|> c";
    links(before, "x", "https://a.b", "a [x|](https://a.b) c");
    links(
        before,
        "https://a.b",
        "https://c.d",
        "a [https://a.b|](https://c.d) c",
    );
    links(before, "https://c.d", "https://c.d", "a <https://c.d|> c");
    links(before, "https://a.b", "", "a https://a.b| c");
    links(before, "x", "", "a x| c");
    stays(before, "https://a.b", "https://a.b");
}

#[test]
fn a_link_goes_and_its_text_stays() {
    links("a [«b *c*»](u \"t\") d", "b c", "", "a «b *c»* d");
    links("a [«b»](u) d", "x", "", "a «x» d");
    links("a [«b»](u) d", "", "", "a «b» d");
    links("[«![d](u)»](v)", IMAGE, "", "«![d](u)»");
    // The text alone would be a list.
    stays("[«1.»](u) b", "1.", "");
}

#[test]
fn the_text_of_a_task_becomes_a_link() {
    links(
        "- [ ] buy «milk»\n",
        "milk",
        "a.b",
        "- [ ] buy [«milk»](a.b)\n",
    );
    links("- [x] [«a»](u)\n", "a", "", "- [x] «a»\n");
}

#[test]
fn text_behind_a_price_gets_no_link() {
    // It would make a formula of `$5-$`.
    stays("From $5-$«10» a day", "10", "u");
}

#[test]
fn a_link_that_would_make_a_table_of_its_lines_is_not_made() {
    // The item takes three of the four columns of a tab, so its lines have an indent of one.
    let items = [
        "1. «&amp; [a]\n\t[a]  `a\n\tb` \n\t| a |»\n\t|---|\n",
        "1. «x\n\t| a |»\n\t|---|\n",
        "- «x\n\t| a |»\n\t|---|\n",
        "- [ ] «x\n\t| a |»\n\t|---|\n",
        "1. é b **b *«c***\n\t|» a | b |\n\t|---|---|\n\t| c | d |\n",
    ];
    for text in items {
        stays(text, "new", "v");
    }
    // Here the row of dashes has an indent of four, so it is text.
    links(
        "- «x\n\t  | a |»\n\t  |---|\n",
        "new",
        "v",
        "- [«new»](v)\n\t  |---|\n",
    );
}

#[test]
fn text_after_a_marker_and_a_tab_becomes_a_link() {
    links(">\t«b» c", "b", "u", ">\t[«b»](u) c");
    links("> >\t«b»\n> >\tc", "b", "u", "> >\t[«b»](u)\n> >\tc");
}

#[test]
fn other_text_leaves_no_marks_of_the_text_it_replaces() {
    links("«a *b* c»", "new", "u", "[«new»](u)");
    links("«a `b` c» d", "new", "u", "[«new»](u) d");
    links("[a **b** c|](u)", "new", "u", "[new|](u)");
    links("[a **b** c|](u)", "new", "", "new|");
    links(
        "[a **b** `c`|][d]\n\n[d]: u",
        "new",
        "u",
        "[new|][d]\n\n[d]: u",
    );
    links("**«a *b* c»**", "new", "u", "**[«new»](u)**");
    // The marks around all of the text stay, unless the new text would be read with them.
    links("b *[a|](u)* c", "new", "", "b *new|* c");
    links("b *[a|](u)* c", "*", "", "b *| c");
}
