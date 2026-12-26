use proptest::prelude::*;

use crate::math::tests::{SIGNS, leaves, shape, time};
use crate::{Block, Inline, flatten_text, parse, parse_for_reading};

/// The inlines as text: a link is `[text](address)`, bold is `**`, italics are `_`, a formula has its signs.
fn written(inlines: &[Inline<'_>]) -> String {
    let around = |sign: &str, inlines: &[Inline<'_>]| format!("{sign}{}{sign}", written(inlines));
    let of_one = |inline: &Inline<'_>| match inline {
        Inline::Text(text) => text.to_string(),
        Inline::Html(tag) => format!("{{{tag}}}"),
        Inline::Code(code) => format!("`{code}`"),
        Inline::Emphasis { inlines } => around("_", inlines),
        Inline::Strong { inlines } => around("**", inlines),
        Inline::Strikethrough { inlines } => around("~~", inlines),
        Inline::Link { dest, inlines } => format!("[{}]({dest})", written(inlines)),
        Inline::Image { dest, alt } => format!("![{alt}]({dest})"),
        Inline::Math { tex, .. } => format!("${tex}$"),
    };
    inlines.iter().map(of_one).collect()
}

/// Checks the leaves of `text`, one on each line of `expected`.
#[track_caller]
fn check(text: &str, expected: &str) {
    let blocks = parse_for_reading(text);
    let all: Vec<String> = leaves(&blocks).into_iter().map(written).collect();
    assert_eq!(all.join("\n"), expected, "{text:?}");
}

/// Checks that all of `text` is one text.
#[track_caller]
fn check_plain(text: &str) {
    check(text, text);
}

#[test]
fn gfm_examples() {
    let search = "[www.google.com/search?q=Markup+(business)](http://www.google.com/search?q=Markup+(business))";
    for (text, expected) in [
        (
            "www.commonmark.org",
            "[www.commonmark.org](http://www.commonmark.org)",
        ),
        (
            "Visit www.commonmark.org/help for more information.",
            "Visit [www.commonmark.org/help](http://www.commonmark.org/help) for more information.",
        ),
        (
            "Visit www.commonmark.org.",
            "Visit [www.commonmark.org](http://www.commonmark.org).",
        ),
        (
            "Visit www.commonmark.org/a.b.",
            "Visit [www.commonmark.org/a.b](http://www.commonmark.org/a.b).",
        ),
        ("www.google.com/search?q=Markup+(business)", search),
        (
            "www.google.com/search?q=Markup+(business)))",
            &format!("{search}))"),
        ),
        (
            "(www.google.com/search?q=Markup+(business))",
            &format!("({search})"),
        ),
        (
            "(www.google.com/search?q=Markup+(business)",
            &format!("({search}"),
        ),
        (
            "www.google.com/search?q=(business))+ok",
            "[www.google.com/search?q=(business))+ok](http://www.google.com/search?q=(business))+ok)",
        ),
        (
            "www.google.com/search?q=commonmark&hl=en",
            "[www.google.com/search?q=commonmark&hl=en](http://www.google.com/search?q=commonmark&hl=en)",
        ),
        (
            "www.google.com/search?q=commonmark&hl;",
            "[www.google.com/search?q=commonmark](http://www.google.com/search?q=commonmark)&hl;",
        ),
        (
            "www.commonmark.org/he<lp",
            "[www.commonmark.org/he](http://www.commonmark.org/he)<lp",
        ),
        (
            "http://commonmark.org",
            "[http://commonmark.org](http://commonmark.org)",
        ),
        (
            "(Visit https://encrypted.google.com/search?q=Markup+(business))",
            "(Visit [https://encrypted.google.com/search?q=Markup+(business)](https://encrypted.google.com/search?q=Markup+(business)))",
        ),
        (
            "Anonymous FTP is available at ftp://foo.bar.baz.",
            "Anonymous FTP is available at ftp://foo.bar.baz.",
        ),
        ("foo@bar.baz", "[foo@bar.baz](mailto:foo@bar.baz)"),
        (
            "hello@mail+xyz.example isn't valid, but hello+xyz@mail.example is.",
            "hello@mail+xyz.example isn't valid, but [hello+xyz@mail.example](mailto:hello+xyz@mail.example) is.",
        ),
        ("a.b-c_d@a.b", "[a.b-c_d@a.b](mailto:a.b-c_d@a.b)"),
        ("a.b-c_d@a.b.", "[a.b-c_d@a.b](mailto:a.b-c_d@a.b)."),
        ("a.b-c_d@a.b-", "a.b-c_d@a.b-"),
        ("a.b-c_d@a.b_", "a.b-c_d@a.b_"),
    ] {
        check(text, expected);
    }
}

#[test]
fn a_web_address_is_no_markdown() {
    check(
        "https://a.b/__init__.py *x*",
        "[https://a.b/__init__.py](https://a.b/__init__.py) _x_",
    );
    check(
        "https://a.b/a\\_b",
        "[https://a.b/a\\_b](https://a.b/a\\_b)",
    );
    check(
        "https://a.b/?x&amp;y=$1$",
        "[https://a.b/?x&y=$1$](https://a.b/?x&y=$1$)",
    );
    check("www.c.d\\\nx", "[www.c.d](http://www.c.d)\nx");
    check("HTTP://A.b", "[HTTP://A.b](HTTP://A.b)");
}

#[test]
fn marks_around_an_address_stay() {
    let link = "[https://a.b](https://a.b)";
    let www = "[www.a.b](http://www.a.b)";
    check("**https://a.b**", &format!("**{link}**"));
    check("*https://a.b/*", "_[https://a.b/](https://a.b/)_");
    check("~~www.a.b~~", &format!("~~{www}~~"));
    check("\"https://a.b\"", &format!("\"{link}\""));
    check("(https://a.b/(c))", "([https://a.b/(c)](https://a.b/(c)))");
    check("[https://a.b]", &format!("[{link}]"));
    check("_www.a.b_", &format!("_{www}_"));
    check("\\*https://a.b\\*", &format!("*{link}*"));
    check_plain("www.a.b_/c");
    check("https://a.b&amp;", &format!("{link}&"));
    check("https://a.b/[c]]", "[https://a.b/[c]](https://a.b/[c])]");
    // An address that ends in a sign keeps the marks beside it, too.
    check("**https://a.b/²**", "**[https://a.b/²](https://a.b/²)**");
    check(
        "**https://a.b/हिन्दी**",
        "**[https://a.b/हिन्दी](https://a.b/हिन्दी)**",
    );
}

#[test]
fn an_address_ends_where_something_else_starts() {
    let link = "[https://a.b/](https://a.b/)";
    check("https://a.b/`c`", &format!("{link}`c`"));
    check("https://a.b/[x](y)", &format!("{link}[x](y)"));
    check("https://a.b/![x](y)", &format!("{link}![x](y)"));
    check("https://a.b/<b>", &format!("{link}{{<b>}}"));
    check("https://a.b/\u{a0}x", &format!("{link}\u{a0}x"));
    check("https://a.b/[x][r]\n\n[r]: y", &format!("{link}[x](y)"));
}

#[test]
fn a_site_without_a_dot_needs_http() {
    check(
        "http://localhost:8080 www.x. www.x./y xhttp://a.b http://- http://a_b.c www..a",
        "[http://localhost:8080](http://localhost:8080) www.x. www.x./y xhttp://a.b http://- http://a_b.c www..a",
    );
    check_plain("xwww.a.b /www.a.b www._ www.-_. http://__");
    check(
        "http://-a.b www._x.a.b",
        "[http://-a.b](http://-a.b) [www._x.a.b](http://www._x.a.b)",
    );
    check(
        "x`www.y`www.a.b https://münchen.de",
        "x`www.y`www.a.b [https://münchen.de](https://münchen.de)",
    );
    // Only a letter of ASCII is a part of the word before it.
    check(
        "见https://a.b éhttp://c.d",
        "见[https://a.b](https://a.b) é[http://c.d](http://c.d)",
    );
    // The search goes on behind a site that is none.
    check(
        "http://a_b.c/https://d.e",
        "http://a_b.c/[https://d.e](https://d.e)",
    );
}

#[test]
fn no_address_in_code_html_links_and_formulas() {
    check_plain("`https://a.b` `a@b.c`");
    check(
        "x <b title=\"https://a.b\"> y",
        "x {<b title=\"https://a.b\">} y",
    );
    check("[https://a.b](c)", "[https://a.b](c)");
    check("[x a@b.d](c)", "[x a@b.d](c)");
    check("![https://a.b](c)", "![https://a.b](c)");
    check("$https://a.b$", "$https://a.b$");
    check("<https://a.b>", "[https://a.b](https://a.b)");
    // The `[` is escaped, so the `]` in the address ends the outer `[`, and this is no link.
    let link = "[https://a.b/\\[c]](https://a.b/\\[c])";
    check("[x https://a.b/\\[c] y](e)", &format!("[x {link} y](e)"));
    check("![x https://a.b/\\[c] y](e)", &format!("![x {link} y](e)"));
    // With the formula it is one, and has no other link in it.
    let blocks = parse_for_reading("[x $]$ https://a.b](e)");
    assert!(matches!(leaves(&blocks)[0], [Inline::Link { dest, .. }] if dest == "e"));
    check("[x $]$ https://a.b](e)", "[x $]$ https://a.b](e)");
}

#[test]
fn marks_beside_an_address_mean_what_they_did() {
    // A mark is read by the kind of the character before it.
    for last in [
        "a", "é", "/", "&", "—", "€", "Ⓐ", "\u{ad}", "\u{200d}", "\u{e000}", "\u{378}", "😀",
    ] {
        for marked in ["*[y](z)*", "_`y`_", "~~![y](z)~~"] {
            let text = format!("https://a.b/x{last}{marked}");
            let plain = text.replace("://", ":;;");
            let inlines = |text: &str| without_addresses(leaves(&parse_for_reading(text))[0]);
            let shown = format!("{:?}", inlines(&text)).replace("://", ":;;");
            assert_eq!(shown, format!("{:?}", inlines(&plain)), "{text:?}");
        }
    }
}

#[test]
fn a_formula_wins_only_if_it_starts_first() {
    let link = "[https://a.b/$x$](https://a.b/$x$)";
    check("https://a.b/$x$ $y$", &format!("{link} $y$"));
    check("$y https://a.b/$ x", "$y https://a.b/$ x");
    // The first `$` is in the address, so it starts no formula.
    check(
        "https://a.b/$x ($\\pi$)",
        "[https://a.b/$x](https://a.b/$x) ($\\pi$)",
    );
    // Nor does it stand between the signs of one.
    check(
        "[$a https://b.c/$x]$\\pi$",
        "[$a [https://b.c/$x](https://b.c/$x)]$\\pi$",
    );
    let blocks = parse_for_reading("[$a https://b.c/$x]$\\pi$");
    assert!(matches!(leaves(&blocks)[0], [.., Inline::Math { tex, .. }] if tex == "\\pi"));
    // The first `$` is of an address, so the next two make a formula, and the fourth is of an address again.
    let blocks = parse_for_reading("https://a.b/$x \"$\\alpha_{1}$\" https://c.d/$/e ($\\pi$)");
    let formulas = leaves(&blocks)[0].iter().filter_map(|inline| match inline {
        Inline::Math { tex, .. } => Some(tex.as_str()),
        _ => None,
    });
    assert_eq!(formulas.collect::<Vec<_>>(), ["\\alpha_{1}", "\\pi"]);
    // A formula in code is no exception, and what it leaves is a sign again.
    check(
        "https://a.b/$`x`$ $\\pi$",
        "[https://a.b/$](https://a.b/$)`x`$ $\\pi$",
    );
    check(
        "https://a.b/$`x`$`y`$",
        "[https://a.b/$](https://a.b/$)`x`$y$",
    );
}

#[test]
fn an_address_of_a_link_with_a_formula_in_its_text_stays() {
    for (start, end) in [("[", "](https://b.c)"), ("![", "](https://b.c)")] {
        let text = format!("https://a.b {start}x $]0,1]$ y{end}");
        check(
            &text,
            &format!("[https://a.b](https://a.b) {start}x $]0,1]$ y{end}"),
        );
        let blocks = parse_for_reading(&text);
        assert!(matches!(
            leaves(&blocks)[0].last(),
            Some(Inline::Link { dest, .. } | Inline::Image { dest, .. }) if dest == "https://b.c"
        ));
    }
    // Nor is a link with a formula in its text a part of the address before it.
    check(
        "https://a.b/[x $]$ y](c)",
        "[https://a.b/](https://a.b/)[x $]$ y](c)",
    );
    let blocks = parse_for_reading("https://a.b/![x $]$ y](c)");
    assert!(
        matches!(leaves(&blocks)[0], [Inline::Link { .. }, Inline::Image { dest, .. }] if dest == "c")
    );
    // The second address starts before the formula in it, which is one only without the `$` of the first address.
    check(
        "https://a.b/$x b$c,$d https://c.d/$e$",
        "[https://a.b/$x](https://a.b/$x) b$c,$d [https://c.d/$e$](https://c.d/$e$)",
    );
    check("[$]$](<https://a.b/x y>)", "[$]$](https://a.b/x y)");
    check("[$]$](/a 'https://a.b')", "[$]$](/a)");
    check(
        "[$]$](https://a.b) https://c.d/_e_f",
        "[$]$](https://a.b) [https://c.d/_e_f](https://c.d/_e_f)",
    );
}

#[test]
fn an_address_right_before_a_formula_costs_no_other_address() {
    let link = |address: &str| format!("[{address}]({address})");
    let (first, second) = (link("https://a.b"), link("https://b.c/"));
    // The first reading has another address there, which starts in a formula, or a link around it.
    check(
        "https://a.b $$x http://y$$,https://b.c/$`z`$",
        &format!("{first} $x http://y$,{second}$z$"),
    );
    check(
        "https://a.b [ https://b.c/$x$ [y $]$ z](d) ](c)",
        &format!("{first} [ {second}$x$ [y $]$ z](d) ](c)"),
    );
}

#[test]
fn an_address_in_a_damaged_link_or_tag_costs_nothing_else() {
    let link = |address: &str| format!("[{address}]({address})");
    let (first, second) = (link("https://a.b"), link("https://b.c/\"d"));
    for (start, end) in [
        ("[a](b \"", "\")"),
        ("<a b=\"", " f\">"),
        ("<a b='c' d=\"", "\" >"),
    ] {
        check(
            &format!("https://a.b $x$ {start}https://b.c/\"d{end}"),
            &format!("{first} $x$ {start}{second}{end}"),
        );
    }
    check(
        "https://a.b [a](https://b.c/(d \"e\")",
        &format!("{first} [a]({} \"e\")", link("https://b.c/(d")),
    );
    check(
        "https://a.b <a b=https://b.c/?x=1 >",
        &format!("{first} <a b={} >", link("https://b.c/?x=1")),
    );
    check(
        "https://a.b <a b=\"https://b.c/\"x/>y >",
        &format!("{first} <a b=\"{} >", link("https://b.c/\"x/>y")),
    );
    // In code a `\` escapes nothing, so the last two signs belong together, and the first starts no code.
    let address = link("https://b.c/\\``");
    check(
        "https://a.b `https://b.c/\\``",
        &format!("{first} `{address}"),
    );
    let address = link("https://b.c/`\\``x");
    check(
        "https://a.b https://b.c/`\\``x",
        &format!("{first} {address}"),
    );
    // A control character keeps this from being a link.
    for (sign, shown) in [("\0", "\u{fffd}"), ("\u{7f}", "\u{7f}")] {
        check(
            &format!("https://a.b https://b.c/[d]({sign})"),
            &format!("{first} {}", link(&format!("https://b.c/[d]({shown})"))),
        );
    }
    // A formula that does not come back costs no address.
    check(
        "[$]$ ](/a '$b$') https://a.b",
        &format!("[$]$ ](/a '$b$') {first}"),
    );
}

#[test]
fn an_address_beside_a_formula_and_a_reference_link() {
    check(
        "$x$ https://a.b [c][d]\n\n[d]: /e",
        "$x$ [https://a.b](https://a.b) [c](/e)",
    );
}

#[test]
fn lines_and_cells() {
    for line_break in ["\n", "\r\n", "\r"] {
        check(
            &"> https://a.b/c\n> www.d.e".replace('\n', line_break),
            "[https://a.b/c](https://a.b/c) [www.d.e](http://www.d.e)",
        );
        check(
            &"- >www.a.b `x\n  > y`\n  >www.d.e".replace('\n', line_break),
            "[www.a.b](http://www.a.b) `x y` [www.d.e](http://www.d.e)",
        );
    }
    check(
        "| https://a.b/x\\|y |www.c.d|\n|-|-|",
        "[https://a.b/x|y](https://a.b/x|y)\n[www.c.d](http://www.c.d)",
    );
    check("- [ ] www.a.b", "[www.a.b](http://www.a.b)");
    check("# www.a.b", "[www.a.b](http://www.a.b)");
}

#[test]
fn mail_is_found_after_the_marks() {
    check("_a@b.c_", "_[a@b.c](mailto:a@b.c)_");
    check("a\\_x@b.c", "[a_x@b.c](mailto:a_x@b.c)");
    check("<a@b.c>", "[a@b.c](mailto:a@b.c)");
    check("a&#64;b.c", "[a@b.c](mailto:a@b.c)");
    check("a&commat;b.c", "[a@b.c](mailto:a@b.c)");
    check("müller@b.de", "[müller@b.de](mailto:müller@b.de)");
    check(
        "(a@b.c), d@e.f.",
        "([a@b.c](mailto:a@b.c)), [d@e.f](mailto:d@e.f).",
    );
    check(
        "- a@b.c\n\n> |a@b.c|\n> |-|",
        "[a@b.c](mailto:a@b.c)\n[a@b.c](mailto:a@b.c)",
    );
    check_plain("a@b @b.c a@b..c a@.b a@");
}

#[test]
fn a_mail_address_ends_with_a_letter() {
    check_plain("react@18.2.0 a@b.c1 a@b.c1. a@b.c٣ a@b.co- a@b.co_ a@b.co_.");
    check("a@b.co.", "[a@b.co](mailto:a@b.co).");
    check("a@1b.co", "[a@1b.co](mailto:a@1b.co)");
    // A mark at the end belongs to what it stands on.
    check("a@b.भी", "[a@b.भी](mailto:a@b.भी)");
    check_plain("a@18.2.0\u{301} a@b.1\u{fe0f}\u{20e3} a@b.co-\u{301} a@b.\u{301}");
}

#[test]
fn no_mail_after_a_scheme() {
    check("ssh://git@a.b x@y.z", "ssh://git@a.b [x@y.z](mailto:x@y.z)");
    check_plain("ftp://me@a.b");
    check(
        "ssh://**git@a.b** x@y.z",
        "ssh://**git@a.b** [x@y.z](mailto:x@y.z)",
    );
    check("ssh://a*b\nx@y.z*", "ssh://a_b [x@y.z](mailto:x@y.z)_");
    // Also when the parts of the `://` are not in one text.
    for text in [
        "ssh:\\//*git@a.b*",
        "ssh:&#47;/_git@a.b_",
        "ssh:*//git@a.b*",
    ] {
        let blocks = parse_for_reading(text);
        assert!(!format!("{blocks:?}").contains("mailto:"), "{text:?}");
    }
    check(
        "a: //x@y.z ://b x@y.z",
        "a: //[x@y.z](mailto:x@y.z) ://b [x@y.z](mailto:x@y.z)",
    );
}

#[test]
fn the_other_modes_see_no_addresses() {
    let text = "https://a.b www.c.d e@f.g";
    assert_eq!(leaves(&parse(text)), [[Inline::Text(text.into())]]);
}

#[test]
fn the_time_for_addresses_grows_with_the_length() {
    for (start, piece, end) in [
        ("", "_www.a_b", ""),
        ("", "_http://a_b", ""),
        ("", "www.a.b_:_", ""),
        ("x", "www.", ""),
        ("", "_www..", ""),
        ("", "a@b.c,", ""),
        ("", "a@", ""),
        ("ssh://", "a@b.c ", ""),
        ("https://a.b/", ")", ""),
        ("https://a.b/", "[", ""),
        ("https://a.b/", "[]", ""),
        ("https://a.b/", "&a;", ""),
        ("https://a.b/", "&a", ";"),
        ("", "https://a.b/ ", ""),
        ("", "https://a.b/$x$ $\\pi$ ", ""),
    ] {
        let (few, many) = (
            time(start, piece, 10_000, end),
            time(start, piece, 100_000, end),
        );
        assert!(many < few * 30, "{start}{piece:?}: {few:?}, {many:?}");
    }
}

/// `blocks` with the plain addresses as text again, and texts that touch as one.
pub(crate) fn without_addresses(inlines: &[Inline<'_>]) -> Vec<Inline<'static>> {
    let mut out: Vec<Inline<'static>> = Vec::new();
    for inline in inlines {
        let own = own_without_addresses(inline);
        match (out.last_mut(), own) {
            (Some(Inline::Text(last)), Inline::Text(text)) => last.to_mut().push_str(&text),
            (_, own) => out.push(own),
        }
    }
    out
}

fn own_without_addresses(inline: &Inline<'_>) -> Inline<'static> {
    let own = |text: &str| text.to_owned().into();
    match inline {
        Inline::Text(text) => Inline::Text(own(text)),
        // A leaf that is read again has `\n` for each line break.
        Inline::Html(tag) => Inline::Html(own(&tag.replace("\r\n", "\n").replace('\r', "\n"))),
        Inline::Code(code) => Inline::Code(own(code)),
        Inline::Emphasis { inlines } => Inline::Emphasis {
            inlines: without_addresses(inlines),
        },
        Inline::Strong { inlines } => Inline::Strong {
            inlines: without_addresses(inlines),
        },
        Inline::Strikethrough { inlines } => Inline::Strikethrough {
            inlines: without_addresses(inlines),
        },
        Inline::Link { dest, inlines } => {
            let text = flatten_text(inlines);
            let prefix = dest.strip_suffix(&*text);
            if matches!(prefix, Some("" | "http://" | "mailto:")) {
                return Inline::Text(own(&text));
            }
            Inline::Link {
                dest: own(dest),
                inlines: without_addresses(inlines),
            }
        }
        Inline::Image { dest, alt } => Inline::Image {
            dest: own(dest),
            alt: own(alt),
        },
        Inline::Math {
            tex,
            source,
            is_display,
        } => Inline::Math {
            tex: tex.clone(),
            source: source.clone(),
            is_display: *is_display,
        },
    }
}

fn all_without_addresses(blocks: &[Block<'_>]) -> Vec<Vec<Inline<'static>>> {
    leaves(blocks).into_iter().map(without_addresses).collect()
}

const ADDRESSES: [&str; 5] = [
    " https://a.b/c ",
    " www.d.e ",
    " x@y.z ",
    " http://f:80/?q=1&amp;r ",
    " HTTPS://é.b/. ",
];
const DEFINITIONS: [&str; 5] = [
    "\n\n[r]: /r\n",
    "\n\n[1]: /1\n",
    "\n|-|-|\n",
    "\n===\n",
    "<a b=\"",
];
/// What starts, ends or is near an address.
const PARTS: [&str; 24] = [
    "https://", "http://", "HTTP://", "www.", "a.b", "a_b.c", "/", "x@y.z", "@", ".", "-", ":",
    "\"", "'", "(", ")", ";", "&hl;", "<", ">", "$", "$x$", "\u{1}", "\0",
];
/// What makes links, code and tags, with an address in it or beside it. A `$` has a space around its formula, or it could
/// belong to an address.
const AROUND: [&str; 20] = [
    "https://a.b/",
    "https://c.d ",
    "https://a.b/[",
    "x",
    "[",
    "![",
    "](c)",
    "](",
    ")",
    " \"",
    "\")",
    "`",
    "\\`",
    "\\[",
    "<a b=\"",
    "\">",
    "\0",
    " $]$ ",
    " $\"$ ",
    "\n",
];

/// The addresses of links and images, the code, the tags and the formulas in `inlines`, but for the plain addresses.
fn marked(inlines: &[Inline<'_>], out: &mut Vec<String>) {
    for inline in inlines {
        match inline {
            Inline::Text(_) => {}
            Inline::Html(tag) => out.push(format!("tag {tag}")),
            Inline::Code(code) => out.push(format!("code {code}")),
            Inline::Math { source, .. } => out.push(format!("formula {source}")),
            Inline::Image { dest, .. } => out.push(format!("image {dest}")),
            Inline::Link { dest, inlines } => {
                if flatten_text(inlines) != *dest {
                    out.push(format!("link {dest}"));
                }
                marked(inlines, out);
            }
            Inline::Emphasis { inlines }
            | Inline::Strong { inlines }
            | Inline::Strikethrough { inlines } => marked(inlines, out),
        }
    }
}

fn all_marked(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for inlines in leaves(&parse_for_reading(text)) {
        marked(inlines, &mut out);
    }
    out
}

fn document(pieces: Vec<&'static str>) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(pieces), 0..=14).prop_map(|all| all.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn all_but_the_addresses_is_as_without_them(
        text in document([&ADDRESSES[..], &SIGNS[..], &DEFINITIONS[..]].concat())
    ) {
        let (before, after) = (parse(&text), parse_for_reading(&text));
        prop_assert_eq!(shape(&before), shape(&after));
        prop_assert_eq!(all_without_addresses(&before), all_without_addresses(&after));
    }

    #[test]
    fn an_address_costs_nothing_around_it(text in document(AROUND.to_vec())) {
        // Signs of the same kind, but no address.
        let plain = all_marked(&text.replace("://", ":;;"));
        let plain: Vec<String> = plain.iter().map(|one| one.replace(":;;", "://")).collect();
        prop_assert_eq!(plain, all_marked(&text));
    }

    #[test]
    fn parts_of_addresses_change_no_blocks(
        text in document([&PARTS[..], &ADDRESSES[..], &SIGNS[..], &DEFINITIONS[..]].concat())
    ) {
        let (before, after) = (parse(&text), parse_for_reading(&text));
        prop_assert_eq!(shape(&before), shape(&after));
        let has_mark = text.contains('\u{1}');
        let shows_mark = format!("{after:?}").contains("\\u{1}");
        prop_assert!(has_mark || !shows_mark);
    }
}
