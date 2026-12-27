use std::time::{Duration, Instant};

use super::*;
use crate::reading_items;

/// The names of the headings in `text`, in order. Each finds its own heading.
fn names_in(text: &str) -> Vec<String> {
    let items = reading_items(text);
    let names: Vec<_> = names(&items).collect();
    for (index, name) in &names {
        assert_eq!(heading_named(&items, name), Some(*index), "{text:?}");
    }
    names.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn names_are_those_of_github() {
    for (text, expected) in [
        ("## What's new?", &["whats-new"][..]),
        ("# A_b - c", &["a_b---c"]),
        ("# *a* [b](c)", &["a-b"]),
        ("## 🚀 Start", &["-start"]),
        ("# ![x](y) a", &["-a"]),
        ("# **![x](y)** a", &["-a"]),
        ("# a <b>c</b>", &["a-c"]),
        ("# *a <b>c</b>* [<i>d](e)", &["a-c-d"]),
        ("# `a b` ~~c~~", &["a-b-c"]),
        ("# Größe", &["größe"]),
        ("# हिन्दी", &["हिन्दी"]),
        ("# ٣ x²", &["٣-x"]),
        ("# می\u{200c}خواهم", &["می\u{200c}خواهم"]),
        ("# क्\u{200d}ष", &["क्\u{200d}ष"]),
        ("# 👩\u{200d}💻 Code", &["\u{200d}-code"]),
        ("# Ⅷ 〇 a‿b＿c", &["ⅷ-〇-a‿b＿c"]),
        ("# Ⓐ 🅰 ①", &["ⓐ-🅰-"]),
        ("# a\u{200b}\u{ad}\u{200e}\u{2060}b", &["ab"]),
        ("# İ", &["i\u{307}"]),
        ("# $x_1$ a", &["x_1-a"]),
        ("$a\nb$ c\n===", &["ab-c"]),
        ("$a\nb$ ![x](y) c\n===", &["ab--c"]),
        ("- *$a\n  b$* c\n  ===", &["ab-c"]),
        ("# ΟΔΟΣ\n# οδος\n# οδοσ", &["οδοσ", "οδος", "οδοσ-1"]),
        ("# a\u{a0}b\tc", &["abc"]),
        ("# https://a.b/c", &["httpsabc"]),
        ("a b\n===", &["a-b"]),
        ("- # A", &["a"]),
        ("1. - # ![x](y) A", &["-a"]),
        ("- [x]\n  # B", &["b"]),
        ("> # C", &["c"]),
        ("# a\n# a\n# a-1", &["a", "a-1", "a-1-1"]),
        ("# a-1\n# a\n# a\n# a", &["a-1", "a", "a-2", "a-3"]),
        ("# ?\n# !", &["", "-1"]),
        ("a\n\n|b|\n|-|\n\n```\n# c\n```", &[]),
    ] {
        assert_eq!(names_in(text), expected, "{text:?}");
    }
}

#[test]
fn the_case_counts_only_when_nothing_fits() {
    let items = reading_items("# a\n\ntext\n\n## What's new?\n\n# ΑΣ\n\n# ΑΣ/Β");
    for (name, index) in [
        ("A", 0),
        ("WHATS-NEW", 2),
        ("whats-new", 2),
        ("ας", 3),
        ("ασ", 3),
        ("ΑΣ", 3),
        ("αςβ", 4),
        ("ΑΣΒ", 4),
    ] {
        assert_eq!(heading_named(&items, name), Some(index), "{name}");
    }
    for name in ["b", "", "text", "a-1", "a "] {
        assert_eq!(heading_named(&items, name), None, "{name:?}");
    }
}

#[test]
fn equal_headings_take_time_in_proportion() {
    /// The best time of three to find the last of `count` headings.
    fn time(count: usize, heading: fn(usize) -> String, last: &str) -> Duration {
        let text: String = (0..count).map(heading).collect();
        let items = reading_items(&text);
        let times = (0..3).map(|_| {
            let started = Instant::now();
            assert_eq!(heading_named(&items, last), Some(count - 1), "{last}");
            started.elapsed()
        });
        times.min().expect("three times")
    }
    let equal = |_| "# a\n".to_owned();
    // Each name that a second `a` would get is taken by the time that it comes.
    let numbered = |number| match number {
        0 => "# a\n".to_owned(),
        _ => format!("# a-{number}\n"),
    };
    for heading in [equal as fn(usize) -> String, numbered] {
        let few = time(10_000, heading, "a-9999");
        let many = time(100_000, heading, "a-99999");
        assert!(many < few * 30, "{few:?}, {many:?}");
    }
}
