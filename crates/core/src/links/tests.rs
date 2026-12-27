use std::path::{Path, PathBuf};

use proptest::prelude::*;

use super::*;
use crate::images::image_source;
use crate::paths::goes_to_net;
use crate::signs::is_unseen;

fn of(dest: &str) -> LinkTarget {
    link_target(dest, Some(Path::new("docs")))
}

#[track_caller]
fn check_web(dest: &str, address: &str) {
    let expected = LinkTarget {
        address: address.to_owned(),
        goal: Ok(Goal::Web),
    };
    assert_eq!(of(dest), expected, "{dest:?}");
}

#[track_caller]
fn check_refused(dest: &str, refusal: Refusal) {
    assert_eq!(of(dest).goal, Err(refusal), "{dest:?}");
}

#[track_caller]
fn check_shown(address: &str, site: &str, rest: &str) {
    let shown = shown_address(address);
    assert_eq!((&*shown.site, &*shown.rest), (site, rest), "{address:?}");
}

fn heading(name: &str) -> Goal {
    Goal::Heading(name.to_owned())
}

fn file(path: impl Into<PathBuf>, heading: Option<&str>) -> Goal {
    Goal::File {
        path: path.into(),
        heading: heading.map(str::to_owned),
    }
}

#[test]
fn a_web_address_goes_to_the_web() {
    for (dest, address) in [
        ("HTTPS://a.b/ü c", "https://a.b/%C3%BC%20c"),
        (
            "https://a.b/[1]{id}|\\x\"^",
            "https://a.b/%5B1%5D%7Bid%7D%7C%5Cx%22%5E",
        ),
        (
            "https://a.b/100%?q=%41+'(*~#é",
            "https://a.b/100%25?q=%41+'(*~#%C3%A9",
        ),
        ("https://a.b/<`>%4", "https://a.b/%3C%60%3E%254"),
        (" https://a.b/&#\n", "https://a.b/&#"),
        ("https://a.b/x\ny", "https://a.b/x%0Ay"),
    ] {
        check_web(dest, address);
    }
    for address in [
        "https://münchen.de",
        "https://उदाहरण.भारत/",
        "https://例え.テスト/",
        "http://a_b.c-d.e",
        "http://localhost:8080",
        "http://[::1]:80/",
        "https://[2001:db8::7]",
        "http://[::ffff:1.2.3.4]/x",
        "https://user:pass@a.b/",
        "https://good.com@evil.com",
        "https://a.b:0080/",
        "https://a.b?x",
        "https://a.b#x",
    ] {
        check_web(address, address);
    }
}

#[test]
fn a_mail_address_keeps_only_its_harmless_fields() {
    for (dest, address) in [
        (
            "MAILTO:a@b.c?SUBJECT=x y&cc=d@e.f&cc=g@h.i",
            "mailto:a@b.c?SUBJECT=x%20y&cc=d@e.f&cc=g@h.i",
        ),
        (
            "mailto:a@b.c?attach=/etc/passwd&body=x%0Ay",
            "mailto:a@b.c?body=x%0Ay",
        ),
        ("mailto:a@b.c?%61ttach=x", "mailto:a@b.c"),
        ("mailto:a@b.c?attach=x", "mailto:a@b.c"),
        (
            "mailto:a@b.c?subject=x%0D%0aBcc:d@e.f",
            "mailto:a@b.c?subject=xBcc:d@e.f",
        ),
        (
            "mailto:a@b.c?subject=x\r\nBcc:d@e.f",
            "mailto:a@b.c?subject=xBcc:d@e.f",
        ),
        (
            "mailto:a@b.c?subject=x%26attach=y",
            "mailto:a@b.c?subject=x%26attach=y",
        ),
        (
            "mailto:ü@b.c?subject={x}",
            "mailto:%C3%BC@b.c?subject=%7Bx%7D",
        ),
        (
            "mailto:a@b.c&attach=/etc/passwd",
            "mailto:a@b.c%26attach=/etc/passwd",
        ),
        ("mailto:a%0D%0A@b.c", "mailto:a@b.c"),
        // What is left beside a line break that goes is no new one.
        ("mailto:a@b.c?subject=%0%0AD", "mailto:a@b.c?subject=%250D"),
        (
            "mailto:a@b.c?body=x\ny&bcc=d@e.f",
            "mailto:a@b.c?body=x%0Ay&bcc=d@e.f",
        ),
        ("mailto:a@b.c?su%0Abject=x", "mailto:a@b.c"),
    ] {
        check_web(dest, address);
    }
}

#[test]
fn a_site_with_other_signs_is_refused() {
    for dest in [
        "https://github.com\u{2215}x.evil.com",
        "https://i❤.ws",
        "https://a%2Eb",
        "https://good.com\\.evil.com",
        "https://a b.c",
        "https://日本。jp",
        "https://x².y",
        "http://[::1",
        "http://[fe80::1%25eth0]/",
        "http://[a.b]/",
    ] {
        check_refused(dest, Refusal::Site);
        assert_eq!(of(dest).address, dest);
    }
    for (sign, code) in [
        ('\u{200b}', "%E2%80%8B"),
        ('\u{200c}', "%E2%80%8C"),
        ('\u{202e}', "%E2%80%AE"),
        ('\n', "%0A"),
        ('\u{3164}', "%E3%85%A4"),
        ('\u{fe0f}', "%EF%B8%8F"),
        ('\u{13441}', "%F0%93%91%81"),
    ] {
        let dest = format!("https://a{sign}.b");
        check_refused(&dest, Refusal::Site);
        assert_eq!(of(&dest).address, format!("https://a{code}.b"));
    }
}

#[test]
fn what_is_no_address_of_the_web_is_refused() {
    for dest in [
        "https:a.b",
        "https:\\\\a.b",
        "https:/\\a.b",
        "https:///a.b",
        "https://",
        "https://x@/",
        "https://:80/",
        "https://good.com\\@evil.com",
        "https://good.com\u{200b}@evil.com",
        "https://a\" --x \"@evil.com",
        "https://a b@evil.com",
        "https://{a}@evil.com",
        "https://a.b:+443",
        "https://a.b:80:80",
        "https://[::1]x",
        &format!("https://a.b:{}80", "0".repeat(300)),
        &format!("https://a.b/{}", "a".repeat(9_000)),
        // Too long only with its codes.
        &format!("https://a.b/{}", "ü".repeat(2_000)),
        &format!("{}.md", "a".repeat(9_000)),
        &format!("#{}", "\u{200b}".repeat(2_000)),
    ] {
        check_refused(dest, Refusal::Address);
    }
}

#[test]
fn other_schemes_are_refused() {
    for dest in [
        "javascript:alert(1)",
        "tel:1",
        "ftp://a.b",
        "data:,x",
        "vscode:x",
        "ms-word:x",
        "javascript:\u{202e}x",
    ] {
        check_refused(dest, Refusal::Scheme);
    }
    assert_eq!(of("javascript:\u{202e}x").address, "javascript:%E2%80%AEx");
}

#[test]
fn a_path_to_another_computer_is_refused() {
    for dest in [
        r"\\server\share\a.md",
        "//server/share/a.md",
        r"/\server\share\a.md",
        r"\/server/share/a.md",
        "%5C%5Cserver/share/a.md",
        "%2F/server/share/a.md",
        r"\\?\UNC\server\share\a.md",
        r"\%3F%3F\UNC\server\share\a.md",
        r"\\.\pipe\a",
        "file://server/share/a.md",
        "file:////server/share/a.md",
        "file:%5C%5Cserver/a.md",
        "file://localhost//server/a.md",
    ] {
        check_refused(dest, Refusal::OtherComputer);
    }
    let without_folder = link_target("//a/b.md", None);
    assert_eq!(without_folder.goal, Err(Refusal::OtherComputer));
}

#[test]
fn only_markdown_files_are_opened() {
    for dest in [
        "a.txt",
        "a.md.exe",
        "a.md/",
        "a",
        ".",
        "a.md%20",
        "a.md.",
        "%TEMP%/a",
        "a%00.md",
        "%FF.md",
        "?x",
        "file:",
        "file://",
        "file://localhost",
        "",
    ] {
        check_refused(dest, Refusal::NotMarkdown);
    }
}

#[test]
fn a_document_without_a_folder_has_no_files_beside_it() {
    for dest in ["a.md", "a.txt"] {
        assert_eq!(link_target(dest, None).goal, Err(Refusal::NoFolder));
    }
    assert_eq!(link_target("#a", None).goal, Ok(heading("a")));
    let path = std::env::temp_dir().join("a.md");
    let text = path.to_str().expect("a plain path");
    assert_eq!(link_target(text, None).goal, Ok(file(&path, None)));
}

#[test]
fn a_path_goes_to_a_markdown_file() {
    for (dest, path) in [
        ("a.md", "a.md"),
        ("../b/a.MD", "../b/a.MD"),
        ("a%20b.markdown", "a b.markdown"),
        ("ü.mdown", "ü.mdown"),
        ("a.mkdn", "a.mkdn"),
        ("a%23b.md", "a#b.md"),
        ("a\u{a0}b.md", "a\u{a0}b.md"),
        ("file:a.md", "a.md"),
    ] {
        assert_eq!(of(dest).goal, Ok(file(Path::new("docs").join(path), None)));
    }
    let with_heading = of("a.mkd?raw#x");
    assert_eq!(
        with_heading.goal,
        Ok(file(Path::new("docs").join("a.mkd"), Some("x")))
    );
    assert_eq!(with_heading.address, "a.mkd?raw#x");
    assert_eq!(
        of("a.md#caf%C3%A9").goal,
        Ok(file(Path::new("docs").join("a.md"), Some("café")))
    );
    assert_eq!(
        of("a.md#").goal,
        Ok(file(Path::new("docs").join("a.md"), None))
    );
    assert_eq!(of("a\u{a0}b.md").address, "a%C2%A0b.md");

    let path = std::env::temp_dir().join("a.md");
    let text = path.to_str().expect("a plain path");
    assert_eq!(of(text).goal, Ok(file(&path, None)));
    let slashes = text.replace('\\', "/");
    let address = format!("file:///{}", slashes.trim_start_matches('/'));
    assert_eq!(of(&address).goal, Ok(file(&path, None)));

    let share = Path::new(r"\\server\share");
    assert_eq!(
        link_target("a.md", Some(share)).goal,
        Ok(file(share.join("a.md"), None))
    );
}

#[test]
fn a_name_goes_to_a_heading() {
    for (dest, name) in [
        ("#a%20b", "a b"),
        ("#", ""),
        ("#%FF", "%FF"),
        ("#a?b#c", "a?b#c"),
    ] {
        assert_eq!(of(dest).goal, Ok(heading(name)), "{dest:?}");
        assert_eq!(of(dest).address, dest);
    }
}

#[test]
fn windows_names_are_no_files() {
    for path in [
        "a.md:b.md",
        "./a:b.md",
        "C:a.md",
        "CON.md",
        "nul .md",
        "aux/a.md",
        r"b\aux.x\a.md",
        "COM1.md",
        "lpt².x.md",
        "CONIN$.md",
        "conout$/a.md",
        "/C:/a.md",
        "é:/a.md",
    ] {
        assert!(!is_markdown_file(path, true), "{path:?}");
        assert!(is_markdown_file(path, false), "{path:?}");
    }
    for path in [
        "C:/a.md",
        r"C:\a.md",
        "console.md",
        "COM10.md",
        "COM.md",
        "a/COMx.md",
    ] {
        assert!(is_markdown_file(path, true), "{path:?}");
    }
    if cfg!(windows) {
        check_refused("a.md%3Ab.md", Refusal::NotMarkdown);
        check_refused("%43ON.md", Refusal::NotMarkdown);
    }
}

#[test]
fn net_is_another_computer() {
    let is_net = |folder: &str, path: &str| goes_to_net(Some(Path::new(folder)), Path::new(path));
    for (folder, paths) in [
        (
            "/home/u/d",
            &[
                "/net/e/b.md",
                "/NET/e/b.md",
                "/ne\u{200c}t/e/b.md",
                "../../../net/e/b.md",
                "/var/run/../net/e/b.md",
                "/proc/self/root/net/e/b.md",
                "/net/e/../../home/u/b.md",
                "/srv/net/b.md",
                "/home/u/../../net/e/b.md",
                "../../../home/u/net/b.md",
            ][..],
        ),
        ("/Volumes/USB/d", &["../../HD/net/e/b.md"]),
        ("/net/a/d", &["../../e/b.md", "/net/e/b.md"]),
        ("/docs", &["../net/e/b.md"]),
        ("/", &["net/e/b.md"]),
    ] {
        for path in paths {
            assert!(is_net(folder, path), "{path:?} from {folder:?}");
        }
    }
    assert!(goes_to_net(None, Path::new("/net/e/b.md")));
    for (folder, paths) in [
        (
            "/home/u/d",
            &[
                "net/b.md",
                "../net/a/b.md",
                "/home/u/net/b.md",
                "//home/./u/net/b.md",
                "/network/b.md",
                "../../v/b.md",
            ][..],
        ),
        ("/home/u/net/d", &["../b.md", "/srv/b.md"]),
        ("/Volumes/USB/d", &["../net/b.md"]),
        (
            "/net/a/d",
            &["b.md", "../c.md", "/net/a/c.md", "/home/u/b.md"],
        ),
    ] {
        for path in paths {
            assert!(!is_net(folder, path), "{path:?} from {folder:?}");
        }
    }
    if cfg!(unix) {
        let folder = Some(Path::new("/home/u"));
        assert_eq!(
            link_target("/net/e/b.md", folder).goal,
            Err(Refusal::OtherComputer)
        );
        assert_eq!(image_source("/net/e/b.png", folder), None);
    }
}

#[test]
fn the_box_shows_the_site_first() {
    check_shown("https://u:p@a.b:80/c", "https://…@a.b:80", "/c");
    check_shown("https://good.com@evil.com", "https://…@evil.com", "");
    check_shown("https://a.b?x@y", "https://a.b", "?x@y");
    check_shown("mailto:a@b.c", "", "mailto:a@b.c");
    check_shown("../a.md", "", "../a.md");
    check_shown("https:a.b", "", "https:a.b");
    assert_eq!(
        shown_address("https://u:p@a.b:80/c").to_string(),
        "https://…@a.b:80/c"
    );
}

#[test]
fn a_long_address_is_cut() {
    let site = format!("https://{}evil.com/", "a.".repeat(5_000));
    let shown = shown_address(&site);
    assert!(shown.site.starts_with('…') && shown.site.ends_with("evil.com"));

    let long = "ü".repeat(1_000_000);
    let chars = |text: &str| text.chars().count();
    let shown = shown_address(&format!("https://{long}/{long}"));
    assert_eq!((chars(&shown.site), chars(&shown.rest)), (301, 301));
    assert!(shown.rest.starts_with('/') && shown.rest.ends_with('…'));

    let shown = shown_address(&format!("a{long}b"));
    assert_eq!((chars(&shown.site), chars(&shown.rest)), (0, 601));
    assert!(shown.rest.starts_with('a') && shown.rest.ends_with('b'));
    let whole = "ü".repeat(600);
    assert_eq!(shown_address(&whole).rest, whole);
}

/// What random addresses are made of.
const PIECES: [&str; 51] = [
    "http:",
    "HTTPS:",
    "https://",
    "mailto:",
    "file:",
    "file://",
    "javascript:",
    "//",
    "/",
    "\\",
    ":",
    "@",
    "?",
    "#",
    "&",
    "=",
    "%",
    "%0",
    "%0A",
    "%0d",
    "%2F",
    "%5C",
    "%00",
    "%FF",
    "[",
    "]",
    "[::1]",
    "..",
    ".",
    "net",
    ".md",
    "con",
    "C:",
    "a",
    "b.c",
    "80",
    "subject",
    "body",
    "attach",
    " ",
    "\n",
    "\r",
    "\0",
    "\u{202e}",
    "\u{200b}",
    "\u{3164}",
    "ü",
    "∕",
    "❤",
    "\u{fe0f}",
    "\"",
];

fn address() -> impl Strategy<Value = String> {
    let pieces = prop::collection::vec(prop::sample::select(&PIECES[..]), 0..=12);
    pieces.prop_map(|all| all.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn an_address_is_safe_to_show_and_to_send(dest in address()) {
        let target = of(&dest);
        let address = &target.address;
        prop_assert!(!address.contains(is_unseen), "{:?}", address);
        // The address that was copied leads where the link does.
        if target.goal.is_ok() {
            prop_assert_eq!(&of(address), &target);
        }

        let shown = shown_address(address);
        match &target.goal {
            Ok(Goal::Web) if address.starts_with("mailto:") => {
                prop_assert!(address.is_ascii());
                let (to, fields) = address.split_once('?').unwrap_or((address, ""));
                prop_assert!(!to.contains('&'));
                for field in [to].into_iter().chain(fields.split('&')) {
                    let field = field.to_ascii_lowercase();
                    let name = field.split(['=', ':']).next().unwrap_or_default();
                    prop_assert!(["", "mailto", "subject", "body"].contains(&name), "{}", field);
                    let has_break = field.contains("%0a") || field.contains("%0d");
                    prop_assert!(!has_break || field.starts_with("body"));
                }
            }
            Ok(Goal::Web) => {
                let (scheme, rest) = address.split_once("://").expect("a site");
                prop_assert!(scheme == "http" || scheme == "https");
                let site = rest.split(['/', '?', '#']).next().unwrap_or_default();
                let name = site.rsplit('@').next().unwrap_or_default();
                prop_assert!(!name.is_empty() && !site.contains(['\\', '"', ' ']));
                prop_assert!(shown.site.ends_with(name));
                prop_assert!(shown.rest.is_ascii());
            }
            Ok(Goal::File { path, .. }) => {
                let text = path.to_string_lossy();
                prop_assert!(!text.starts_with("//") && !text.starts_with("\\\\"));
                prop_assert!(!text.contains('\0') && text.to_lowercase().ends_with(".md"));
            }
            Ok(Goal::Heading(_)) => prop_assert!(address.starts_with('#')),
            Err(_) => {}
        }
    }
}
