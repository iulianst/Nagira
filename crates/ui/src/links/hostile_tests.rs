use std::cell::RefCell;

use super::shown::Source;
use super::*;
use crate::links::tests::{click, failure, links_of, window};
use crate::tests::helpers::{copying_runtime, primary, settle, state_of};
use nagira_i18n::Message;
use proptest::prelude::*;

/// The most that the box and a message show of an address: 300 characters of its site and of what follows, each with a
/// sign for the rest.
const SHOWN_CHARS: usize = 602;

/// The site in `address` that a browser asks. It reads `\` as `/`, and any number of them before the site.
fn site_of(address: &str) -> &str {
    let (_, after) = address.split_once(':').expect("a scheme");
    let after = after.trim_start_matches(['/', '\\']);
    let site = after
        .split(['/', '\\', '?', '#'])
        .next()
        .unwrap_or_default();
    site.rsplit('@').next().unwrap_or_default()
}

/// Puts the mouse on a link to `dest`, and returns the site and the whole text of the box.
fn in_box(s: &mut State, dest: &str) -> (String, String) {
    let source = Source {
        at: (0, None),
        is_picture: false,
        revision: s.items_revision,
    };
    point(s, source, By::Mouse, Some(dest));
    let shown = nagira_core::links::shown_address(&target(s, dest).address);
    (shown.site.clone(), shown.to_string())
}

/// Addresses with the signs that say where a site begins and ends. About a third of them open.
fn addresses() -> impl Strategy<Value = String> {
    let start = prop_oneof![
        3 => prop::sample::select(vec!["http://", "https://", "HTTPS://", "www.", "mailto:"]),
        1 => prop::sample::select(vec!["", "http:", "https:/", "https:\\\\", "file:", "//", "javascript:"]),
    ];
    let sign = prop_oneof![
        4 => prop::sample::select(vec!["a", "b", "0", ".", "1.2", "ü", "\u{5d0}", "/", "@"]),
        1 => prop::sample::select(vec![
            ":", "\\", "?", "#", "%", "[", "]", "\u{202e}", "\u{2215}", "%2F", "%40", "%5C", "&", "\n", " ", "=", "::1",
        ]),
    ];
    let signs = prop::collection::vec(sign, 0..12);
    (start, signs).prop_map(|(start, signs)| start.to_owned() + &signs.concat())
}

#[test]
fn nothing_opens_but_the_web_and_mail() {
    let page = RefCell::new(window(state_of("a")));
    proptest!(|(dest in addresses())| {
        let mut rt = page.borrow_mut();
        rt.update(|s, tx| follow(s, &dest, tx));
        let asked = rt.take_url_requests();
        rt.update(|s, _| s.dialog = None);
        prop_assert!(asked.len() <= 1);
        for address in asked {
            let is_web = address.starts_with("http://") || address.starts_with("https://");
            prop_assert!(is_web || address.starts_with("mailto:"), "{address:?}");
            prop_assert!(!address.contains(char::is_control), "{address:?}");
            let (site, shown) = in_box(&mut rt.state, &dest);
            if is_web {
                let own = site.split_once("://").map_or("", |(_, own)| own);
                let own = own.strip_prefix("…@").unwrap_or(own);
                prop_assert_eq!(own, site_of(&address), "{:?}", address);
            } else {
                prop_assert_eq!(shown, address);
            }
        }
    });
}

#[test]
fn the_last_link_within_the_limit_opens_and_the_next_is_text() {
    let count = nagira_render::MAX_LINKS;
    let text = "[a](b:c) ".repeat(count - 1) + "[last](https://a.b/last) [next](https://a.b/next)";
    let mut rt = window(state_of(&text));
    rt.update(|_, tx| tx.scroll_to_y("doc", f32::MAX));
    settle(&mut rt);
    let links = links_of(&rt);
    assert!(links.iter().all(|e| e.text.as_deref() != Some("next")));
    click(&mut rt, "last");
    assert_eq!(rt.take_url_requests(), ["https://a.b/last"]);
}

#[test]
fn a_megabyte_is_cut_before_it_is_drawn() {
    let long = "x".repeat(1 << 20);
    for start in ["", "x:", "https://", "https://a.b/", "https://u@"] {
        let text = format!("[a][r] b\n\n[r]: {start}{long}");
        let mut rt = window(state_of(&text));
        let (x, y) = super::tests::place_of(&rt, "a");
        rt.pointer_move(x, y);
        settle(&mut rt);
        let is_part = |key: Option<&str>| key.is_some_and(|key| key.starts_with("link-box-"));
        let elements = rt.elements();
        let parts = elements.iter().filter(|e| is_part(e.key.as_deref()));
        let drawn: usize = parts
            .filter_map(|e| Some(e.text.as_ref()?.chars().count()))
            .sum();
        assert!((300..=SHOWN_CHARS).contains(&drawn), "{start}: {drawn}");
        click(&mut rt, "a");
        let (what, detail) = failure(&rt).expect("a message");
        assert_eq!(what, Message::AddressFailed, "{start}");
        // The marks around the site are not seen.
        assert!(detail.chars().count() <= SHOWN_CHARS + 2, "{start}");
        assert!(rt.take_url_requests().is_empty(), "{start}");
    }
}

/// All Markdown that is copied, but for plain addresses.
const ALL_MARKDOWN: &str = "# A *b*\n\nx **b** _i_ ~~s~~ `c` [l](https://a.b \"t\") <https://c.d> <e@f.g> [r]\\\ny ![alt](i.png) \
$x^2$ &amp; \\*\n\n> q\n>\n> - [ ] t\n> - u\n\n1. o\n   - p\n\n| h | i |\n|---|---|\n| [k](l) | m |\n\n```rs\nlet a = 1;\n```\n\n\
---\n\n<b>h</b>\n\n[r]: https://r.s\n";

const COPIED_TEXT: &str = "A b\nx b i s c l https://c.d e@f.g r\ny [image: alt] $x^2$ & *\nq\n☐ t\n• u\n1. o\n• p\nh\ti\nk\tm\n\
let a = 1;\n<b>h</b>";

const COPIED_HTML: &str = "<p>A <em>b</em></p><p>x <strong>b</strong> <em>i</em> <s>s</s> <code>c</code> l https://c.d e@f.g r\
<br>y [image: alt] $x^2$ &amp; *</p><p>q</p><p>☐ t</p><p>• u</p><p>1. o</p><p>• p</p>\
<table><thead><tr><th>h</th></tr><tr><th>i</th></tr></thead><tbody><tr><td>k</td></tr><tr><td>m</td></tr></tbody></table>\
<pre><code>let a = 1;</code></pre><p>&lt;b&gt;h&lt;/b&gt;</p>";

/// What Select All and Copy put on the clipboard, as text and as HTML.
fn copied(markdown: &str) -> (String, Option<String>) {
    let (mut rt, board) = copying_runtime(markdown);
    for key in ['a', 'c'] {
        rt.key(primary(key));
        settle(&mut rt);
    }
    let copied = board.content().expect("it is copied");
    (copied.text().to_owned(), copied.html().map(str::to_owned))
}

#[test]
fn copying_is_as_before() {
    let (text, html) = copied(ALL_MARKDOWN);
    // These are what the app gave before it knew plain addresses.
    assert_eq!(text, COPIED_TEXT);
    assert_eq!(html.as_deref(), Some(COPIED_HTML));
    let (text, _) = copied("a https://a.b/__init__.py b");
    assert_eq!(text, "a https://a.b/__init__.py b");
}
