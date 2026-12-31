//! How a text is written: what it can have, and what stays of the old one.

use super::{check, texted};
use crate::flowchart::label::{Site, shown};

#[test]
fn signs_that_mean_something() {
    check(&[
        (
            "A[One]",
            "A",
            "#1 #ab ##35;x",
            Some("A[\"#1 #ab ##35;35;x\"]"),
        ),
        ("A[One]", "A", "#x;", Some("A[\"#35;x;\"]")),
        // A browser reads some of these without their `;`.
        (
            "A[One]",
            "A",
            "Q&A &copy &#1",
            Some("A[\"Q&A &amp;copy &amp;#1\"]"),
        ),
        (
            "A[One]",
            "A",
            "50% a/b step 1: go! a-b, it's",
            Some("A[50% a/b step 1: go! a-b, it's]"),
        ),
        ("A[One]", "A", "a//b", Some("A[\"a//b\"]")),
        ("A[One]", "A", "-a", Some("A[\"-a\"]")),
        ("A[One]", "A", "The End.", Some("A[\"The End.\"]")),
        ("A[One]", "A", "friend", Some("A[friend]")),
        ("A[One]", "A", "a\tb", Some("A[\"a\tb\"]")),
        ("A[One]", "A", "50%% a%%", Some("A[\"50%% a%%\"]")),
        // The engine takes what is behind the `;` for a comment, and no code for a `%` is known to it.
        ("A[One]", "A", "a; %%b", None),
        ("A[One]", "A", "\"%%", None),
        // Mermaid takes the line for a direction, for more of the code, or its last `;` away.
        ("A[One]", "A", "direction LR", None),
        ("A[One]", "A", "a\u{2028}b", None),
        ("A[One]", "A", "a\u{0}b", None),
        ("A[One]", "A", "style:\"a\"", None),
        (
            "A[One]",
            "A",
            "style: \"a\"",
            Some("A[\"style: #quot;a#quot;\"]"),
        ),
        (r#"A["`**a**`"]"#, "A", "a`b", None),
        ("A[One]", "A", "``", None),
    ]);
}

/// Mermaid refuses a blank between the marks and a quote mark, but not one behind the quotes.
#[test]
fn quotes_have_no_blank_before_them() {
    check(&[
        ("A[ One ]", "A", "f(x)", Some("A[\"f(x)\" ]")),
        ("A[ One ]", "A", "Two", Some("A[ Two ]")),
        ("A(( ))", "A", "a=b", Some("A((\"a=b\"))")),
        ("A[/ \"One\" /]", "A", "(x)", Some("A[/\"(x)\" /]")),
        ("A[ One ]", "A", "", Some("A[\" \" ]")),
        ("A -->|  yes | B", "-", "a=b", Some("A -->|\"a=b\" | B")),
        ("A -->| yes | B", "-", "no", Some("A -->| no | B")),
        ("A --  yes --> B", "-", "a=b", Some("A --  \"a=b\" --> B")),
        (
            "A@{ label:  One }",
            "A",
            "Two",
            Some("A@{ label:  \"Two\" }"),
        ),
    ]);
}

/// The engine shows them as they are typed, and Mermaid as a heart, a blank and bold.
#[test]
fn signs_that_only_mermaid_reads_stay() {
    check(&[
        (
            "A[\"A dec char:#9829;\"]",
            "A",
            "One dec char:#9829;",
            Some("A[\"One dec char:#9829;\"]"),
        ),
        (
            "A[<b>H</b><sub>2</sub>&nbsp;&copy x]",
            "A",
            "<b>He</b><sub>2</sub>&nbsp;&copy y",
            Some("A[<b>He</b><sub>2</sub>&nbsp;&copy y]"),
        ),
        (
            "A -->|\"<i>a</i>\"| B",
            "-",
            "<i>b</i>\n\\",
            Some("A -->|\"<i>b</i><br>#92;#8203;\"| B"),
        ),
        // With a tag, Mermaid would make a line break of `#92;n`, as with a `<br>`.
        (
            "A[\"H<sub>2</sub>O\"]",
            "A",
            "H<sub>2</sub>O \\n",
            Some("A[\"H<sub>2</sub>O #92;#8203;n\"]"),
        ),
        ("A[\"a <b>b</b>\"]", "A", "$$a>b$$ <b>b</b>", None),
        (
            "A[\"a <b>b</b>\"]",
            "A",
            "$$a>b$$ \\n",
            Some("A[\"$$a>b$$ #92;n\"]"),
        ),
        // Those that are new, or were only text, are text.
        (
            "A[\"#9829; &nbsp;\"]",
            "A",
            "#9830; &nbsp <b>",
            Some("A[\"#35;9830; &amp;nbsp &lt;b>\"]"),
        ),
        (
            "A[\"#35;9829; &amp;nbsp; &lt;b>\"]",
            "A",
            "#9829; &nbsp; <b> x",
            Some("A[\"#35;9829; &amp;nbsp; &lt;b> x\"]"),
        ),
    ]);
}

/// What stays in the text keeps its bytes, as each edit does. They can mean more than what shows.
#[test]
fn the_rest_of_the_text_keeps_its_bytes() {
    let rows = [
        // Codes in a tag, and a comment.
        (
            r"<a href='x?a=1&amp;b=2'>y</a>",
            r"<a href='x?a=1&b=2'>z</a>",
            r"<a href='x?a=1&amp;b=2'>z</a>",
        ),
        ("One<!-- c --> y", "One<!-- c --> z", "One<!-- c --> z"),
        // The same sign as a code and as a text.
        (
            "#35;9829; is #9829;",
            "#9829; is #9829;!",
            "#35;9829; is #9829;!",
        ),
        (
            "&lt;b> is <b>bold</b>",
            "<b> is <b>bolder</b>",
            "&lt;b> is <b>bolder</b>",
        ),
        (
            "&amp;nbsp; is &nbsp;",
            "x &nbsp; is &nbsp; y",
            "x &amp;nbsp; is &nbsp; y",
        ),
        // Changes at both ends.
        (
            "H<sub>2</sub>O",
            "2 H<sub>2</sub>O, wet",
            "2 H<sub>2</sub>O, wet",
        ),
        // Blanks and line breaks that do not show.
        ("<br>One", "\nOne!", "<br>One!"),
        ("<br>One", "One!", "One!"),
        ("One<br>", "One!", "One!<br>"),
        ("a<br>\u{a0}b", "a\n\u{a0}bc", "a<br>\u{a0}bc"),
        ("a<br>\u{a0}b", "a\nbc", "a<br>bc"),
        ("\u{a0}One\u{a0}", "One!", "\u{a0}One!\u{a0}"),
        ("  One  ", "One!", "  One!  "),
        ("a <br> b", "a\nbc", "a <br> bc"),
        // They are beside a line break, and the word next to them changes.
        ("One <br> two", "Ones\ntwo", "Ones <br> two"),
        ("One <br> two", "One\nTwo", "One <br> Two"),
        ("1 <br> 2 <br> 3", "a\nb\n3", "a <br> b <br> 3"),
        (
            "One<br>\u{a0}\u{a0}two",
            "One\n\u{a0}\u{a0}Two",
            "One<br>\u{a0}\u{a0}Two",
        ),
        ("a <br> <br> b", "x\n\ny", "x <br> <br> y"),
        ("a <br> b", "c", "c"),
        // Each way to write a sign or a line break.
        ("a<br>b<br/>c", "a\nb\ncd", "a<br>b<br/>cd"),
        ("a\\nb", "a\nbc", "a\\nbc"),
        ("a &gt; b &amp; c", "a > b & cd", "a &gt; b &amp; cd"),
        ("&quot;a&quot; b", "\"a\" bc", "&quot;a&quot; bc"),
        ("it#apos;s a#59; b", "it's a; bc", "it#apos;s a#59; bc"),
        ("&#9829; y", "&#9829; z", "&#9829; z"),
        // What begins a tag or a comment, far from the change.
        ("One <y two", "Two <y two", "Two <y two"),
        (
            "One<!-- a<br>b --> y",
            "One<!-- a\nb --> z",
            "One<!-- a<br>b --> z",
        ),
        // A text of nothing but line breaks that do not show.
        ("<br>", "One", "One<br>"),
        (" <br><br>", "One", " One<br><br>"),
    ];
    for (old, text, new) in rows {
        let [old, new] = [old, new].map(|own| format!("A[\"{own}\"] --> B"));
        check(&[(&old, "A", text, Some(&new))]);
    }
}

/// Quotes only come for what is new.
#[test]
fn a_text_without_quotes_stays_so() {
    check(&[
        (
            "A[Fish & chips]",
            "A",
            "Fish & chip",
            Some("A[Fish & chip]"),
        ),
        ("A[a * b = c]", "A", "a * b = cd", Some("A[a * b = cd]")),
        ("A[a * b = c]", "A", "a * b == c", Some("A[\"a * b == c\"]")),
        ("A[One <y]", "A", "Two <y", Some("A[Two <y]")),
        // A tag with quote marks or brackets, which cannot be in quotes or needs none.
        (
            "A[<a href=\"x.y\">link</a>]",
            "A",
            "<a href=\"x.y\">links</a>",
            Some("A[<a href=\"x.y\">links</a>]"),
        ),
        (
            "A -->|<i x=\"y\">a</i>| B",
            "-",
            "<i x=\"y\">b</i>",
            Some("A -->|<i x=\"y\">b</i>| B"),
        ),
        // What was within an arrow.
        ("A -- v1.2 --> B", "-", "v1.3", Some("A -- v1.3 --> B")),
        ("A -- x=1 --> B", "-", "y=1", Some("A -- y=1 --> B")),
        ("A == a.b ==> B", "-", "a.bc", Some("A == a.bc ==> B")),
        // What is at an end now, or beside another sign.
        ("A[Tom &amp; Co]", "A", "Tom &", Some("A[Tom &amp;]")),
        ("A[<b>Hi</b> you]", "A", "<b>Hi</b>", Some("A[<b>Hi</b>]")),
        ("A[a = b]", "A", "a =", Some("A[a =]")),
        ("A[5 * 3]", "A", "* 3", Some("A[* 3]")),
        ("A[cost $5]", "A", "$5", Some("A[$5]")),
        ("A[a = b = c]", "A", "a == c", Some("A[a == c]")),
        // Only before an `n` a tag makes a difference to it.
        (
            "A[\"C:#92;Temp<br>x\"]",
            "A",
            "C:\\Temp\ny",
            Some("A[\"C:#92;Temp<br>y\"]"),
        ),
        (
            "A[\"C:#92;new\"]",
            "A",
            "C:\\new\ny",
            Some("A[\"C:#92;#8203;new<br>y\"]"),
        ),
        // An empty text has a blank, which goes again.
        ("A[\" \"]", "A", "x", Some("A[\"x\"]")),
        ("A[cost $1; ok]", "A", "cost $2; ok", Some("A[cost $2; ok]")),
        (
            "A[The end is it]",
            "A",
            "The end was it",
            Some("A[The end was it]"),
        ),
        ("A[friend]", "A", "end", Some("A[\"end\"]")),
        ("A[`code`]", "A", "code2", Some("A[`code2`]")),
        ("A[`code`]", "A", "f(x)", Some("A[\"f(x)\"]")),
        ("A[\" `code` \"]", "A", "f(x)", Some("A[\" `f(x)` \"]")),
        // One backtick alone is only a sign.
        (
            "A@{ label: \"`One\" }",
            "A",
            "One",
            Some("A@{ label: \"One\" }"),
        ),
        ("A -->|`yes`| B", "-", "no", Some("A -->|`no`| B")),
        ("A[/a&nbsp;b]", "A", "/a&nbsp;c", Some("A[\"/a&nbsp;c\"]")),
        // The tag cannot be in quotes.
        ("A -->|<i x=\"y\">a</i>| B", "-", "<i x=\"y\">(a)</i>", None),
    ]);
}

/// A `\` that stays is only written anew where it would be read in another way than it shows.
#[test]
fn a_backslash_that_stays_keeps_its_byte() {
    let rows = [
        // Mermaid does not show it before each sign, and that depends on all of the text. So there it is `#92;`, also
        // with the same sign behind it as before.
        (r"A[a\.b\]", r"c\.b\", Some(r#"A["c#92;.b#92;"]"#)),
        (
            r"A[to \\srv\a]",
            r"to \\srv\b",
            Some(r#"A["to #92;\srv\b"]"#),
        ),
        (r#"A["C:\(x) y"]"#, r"C:\(x) z", Some(r#"A["C:#92;(x) z"]"#)),
        (r"A[C:\New]", r"D:\New", Some(r#"A["D:#92;New"]"#)),
        (r"A[C:\<br>x]", "C:\\\ny", Some(r#"A["C:#92;#8203;<br>y"]"#)),
        (
            r#"A["\\srv\a"]"#,
            r"\\srv\a $$x$$",
            Some(r##"A["#92;\srv\a $$x$$"]"##),
        ),
        (
            r"A[https://x.yy/a\.b]",
            r"x.yy/a\.b",
            Some(r#"A["x.yy/a#92;.b"]"#),
        ),
        (r#"A["`a\_b`"]"#, r"a\_c", Some(r#"A["`a#92;_c`"]"#)),
        // A letter, a digit, a blank or the end comes behind it.
        (r"A[C:\dir]", r"C:\Temp", Some(r"A[C:\Temp]")),
        (r"A[C:\dir]", r"C:\1", Some(r"A[C:\1]")),
        (r"A[C:\dir]", r"C:\", Some(r"A[C:\]")),
        (r"A[C:\dir]", r"C:\日本", Some(r"A[C:\日本]")),
        (r"A[C:\dir x]", r"C:\ x", Some(r"A[C:\ x]")),
        ("A[C:\\\tx]", "D:\\\tx", Some("A[D:\\\tx]")),
        // `\n` is a line break, and `\N` one in Mermaid 13. Before a sign, older ones leave a `\` out.
        (r"A[C:\dir]", r"C:\new", Some(r#"A["C:#92;new"]"#)),
        (r"A[C:\dir]", r"C:\New", Some(r#"A["C:#92;New"]"#)),
        (r"A[C:\dir]", r"C:\.dir", Some(r#"A["C:#92;.dir"]"#)),
        (r"A[C:\dir]", "C:\\\nx", Some(r#"A["C:#92;#8203;<br>x"]"#)),
        // The others stay then.
        (r"A[C:\dir\x]", r"C:\new\x", Some(r#"A["C:#92;new\x"]"#)),
        // Quotes come for something else, and one at their end would take the quote mark along.
        (r"A[C:\dir]", r"C:\dir (x)", Some(r#"A["C:\dir (x)"]"#)),
        (r"A[C:\dir\]", r"C:\d(i)r\", Some(r#"A["C:\d(i)r#92;"]"#)),
        (r#"A["C:\dir"]"#, r"C:\", Some(r#"A["C:#92;"]"#)),
        (r#"A["C:\\"]"#, r"D:\\", Some(r#"A["D:#92;#92;"]"#)),
        (r#"A["C:\\"]"#, r"C:\", Some(r#"A["C:#92;"]"#)),
        (r#"A["C:\\nx"]"#, "D:\\\nx", Some(r#"A["D:#92;#8203;\nx"]"#)),
        (r"A[a\b\c]", r"a\\c", Some(r#"A["a#92;\c"]"#)),
        // At the start it would be a part of the marks.
        (r"A[C\dir]", r"\dir", Some(r#"A["\dir"]"#)),
        (r"A(C\dir)", r"\dir", Some(r"A(\dir)")),
        (r"A[C\dir/]", r"\dir/", Some(r#"A["\dir/"]"#)),
        (r"A[/C\dir/]", r"C:\dir", Some(r"A[/C:\dir/]")),
        // In a text with Markdown too.
        (r#"A["`**a**\b`"]"#, r"**a**\c", Some(r#"A["`**a**\c`"]"#)),
        (r#"A["`**a**\b`"]"#, r"**a**\", Some(r#"A["`**a**\`"]"#)),
        // Without its formula, the `\n` of a text is a line break.
        (r#"A["C:\new $$x$$"]"#, r"C:\new", Some(r#"A["C:#92;new"]"#)),
        (r#"A["a\\ $$x$$"]"#, r"a\\", Some(r#"A["a#92;#92;"]"#)),
        // With a formula it is none, but the last part of the text decides that.
        (
            r#"A["C:\new $$x$$"]"#,
            r"D:\new $$x$$",
            Some(r#"A["D:#92;new $$x$$"]"#),
        ),
        // In code it shows before a sign too, and the quotes for a `#92;` would take the backticks away.
        (r"A[`a\.b`]", r"a\.c", Some(r"A[`a\.c`]")),
        (r"A[`a\.b`]", r"a\.b (x)", Some(r#"A["a#92;.b (x)"]"#)),
        (r"A[`a\.b`]", r"a\.b $$x$$", Some(r#"A["a#92;.b $$x$$"]"#)),
        (r"A[`a\.b` c]", r"`a\.b` d", Some(r"A[`a\.b` d]")),
        (r"A[`a\.b` c]", r"a\.b c", Some(r#"A["a#92;.b c"]"#)),
        (r"A[`a\.b` c]", r"`a\-b` c", None),
        (r"A[run `a\.b`]", r"go `a\.b`", Some(r#"A["go `a#92;.b`"]"#)),
        // YAML reads each one in quotes.
        (
            r#"A@{ label: "C:\dir" }"#,
            r"C:\dirs",
            Some(r#"A@{ label: "C:#92;dirs" }"#),
        ),
        (
            r"A@{ label: C:\dir }",
            r"C:\dirs",
            Some(r#"A@{ label: "C:#92;dirs" }"#),
        ),
    ];
    for (before, text, after) in &rows {
        check(&[(before, "A", text, *after)]);
    }
    check(&[
        (
            r"A -- C:\dir --> B",
            "-",
            r"C:\dirs",
            Some(r"A -- C:\dirs --> B"),
        ),
        (
            r#"A -->|"C:\dir"| B"#,
            "-",
            r"C:\",
            Some(r#"A -->|"C:#92;"| B"#),
        ),
        (r"A -->|C:\dir| B", "-", r"C:\", Some(r"A -->|C:\| B")),
    ]);
}

/// With a tag or a line break in the text, Mermaid reads a blank that does not break as `&nbsp;`, and closes a tag that
/// is open at the end. Both begin with a sign.
#[test]
fn a_backslash_beside_what_mermaid_adds_is_written_anew() {
    let rows = [
        (
            "A[C:\\\u{a0}x<br>y]",
            "C:\\\u{a0}z\ny",
            Some("A[\"C:#92;#8203;\u{a0}z<br>y\"]"),
        ),
        (r"A[<b>C:\d]", r"<b>C:\", Some(r#"A["<b>C:#92;#8203;"]"#)),
        (
            r#"A["`<b>C:\`"]"#,
            r"<b>D:\",
            Some(r#"A["`<b>D:#92;#8203;`"]"#),
        ),
        (
            r#"A["<b>C:\ "]"#,
            r"<b>D:\",
            Some(r#"A["<b>D:#92;#8203; "]"#),
        ),
        (r"A[x<br>C:\d]", "x\nC:\\", Some(r"A[x<br>C:\]")),
        (r"A[<b>C:\d]", r"<b>D:\d", Some(r"A[<b>D:\d]")),
    ];
    for (before, text, after) in &rows {
        check(&[(before, "A", text, *after)]);
    }
}

/// A `#92;` that stays keeps its bytes, but before an `n` in a text with a tag, where it would make a line break of it.
#[test]
fn a_code_of_a_backslash_that_stays_keeps_its_bytes() {
    check(&[
        (
            r#"A["C:#92;.x y"]"#,
            "A",
            r"C:\.x z",
            Some(r#"A["C:#92;.x z"]"#),
        ),
        (
            r#"A["C:#92;.x y"]"#,
            "A",
            "C:\\.x\ny",
            Some(r#"A["C:#92;.x<br>y"]"#),
        ),
        (
            "A[`a` C:#92;.x y]",
            "A",
            "`a` C:\\.x\ny",
            Some("A[`a` C:#92;.x<br>y]"),
        ),
        (
            "A[C:#92;New<br>y]",
            "A",
            "C:\\New\nyz",
            Some("A[C:#92;New<br>yz]"),
        ),
        (
            "A[<b>a</b> C:#92;x]",
            "A",
            r"<b>a</b> C:\",
            Some("A[<b>a</b> C:#92;]"),
        ),
        (
            "B -->|C:#92;.x| C",
            "-",
            "C:\\.x\ny",
            Some("B -->|C:#92;.x<br>y| C"),
        ),
        (
            r#"A["`C:#92;.x y`"]"#,
            "A",
            "C:\\.x\ny",
            Some(r#"A["`C:#92;.x<br>y`"]"#),
        ),
        (
            r#"A["x#92;\dir y"]"#,
            "A",
            "x\\\\dir\ny",
            Some(r#"A["x#92;\dir<br>y"]"#),
        ),
        (
            "A[C:#92;xnew<br>y]",
            "A",
            "C:\\new\ny",
            Some(r#"A["C:#92;#8203;new<br>y"]"#),
        ),
    ]);
}

/// For Mermaid all before an `@` without a blank is the name of an arrow, also `A[x@`.
#[test]
fn an_at_sign_without_a_blank_before_it_gets_quotes() {
    check(&[
        ("A[one a@b]", "A", "onea@b", Some(r#"A["onea@b"]"#)),
        ("A[one a@b]", "A", "one a@bc", Some("A[one a@bc]")),
        ("A[ a@b]", "A", "a@bc", Some("A[ a@bc]")),
        // The blank before the text is enough.
        ("A[ one a@b]", "A", "onea@b", Some("A[ onea@b]")),
        ("A[\u{85}one a@b]", "A", "onea@b", Some("A[\"onea@b\"]")),
        ("A -->| one a@b| B", "-", "onea@b", Some("A -->| onea@b| B")),
        // It had none, so there is one before the text, or Mermaid does not read the chart as it is.
        ("A[a@b]", "A", "a@bc", Some("A[a@bc]")),
        (r"A[C:\d a@b]", "A", r"C:\da@b", Some(r#"A["C:\da@b"]"#)),
        (
            "A -->|one a@b| B",
            "-",
            "onea@b",
            Some(r#"A -->|"onea@b"| B"#),
        ),
        (
            "A -- one a@b --> B",
            "-",
            "onea@b",
            Some("A -- onea@b --> B"),
        ),
        // So is the one before the arrow, and one that keeps an `o` away from the dashes.
        ("A --my a@b--> B", "-", "mya@b", Some("A --mya@b--> B")),
        ("A--my a@b-->B", "-", "onea@b", Some("A-- onea@b-->B")),
        ("A--my a@b-->B", "-", "mya@b", Some(r#"A--"mya@b"-->B"#)),
        ("A--`my a@b`-->B", "-", "onea@b", Some(r#"A--"onea@b"-->B"#)),
        (
            "A e1@--my a@b--> B",
            "-",
            "mya@b",
            Some(r#"A e1@--"mya@b"--> B"#),
        ),
        ("A -- a@b --> B", "-", "a@bc", Some("A -- a@bc --> B")),
        // It can also be behind the text.
        ("A[a b]e1@-->D", "A", "ab", Some(r#"A["ab"]e1@-->D"#)),
        (
            "A[a b]-->B@{ shape: docs }",
            "A",
            "ab",
            Some("A[ab]-->B@{ shape: docs }"),
        ),
    ]);
}

/// A `;` before a `%%` makes a comment of what is behind it, up to the next `;`. An `@` in that is an open one.
#[test]
fn a_backslash_can_be_a_code_to_end_a_comment() {
    check(&[
        (
            r"A[a%% \b@c]",
            "A",
            r"a;%% \b@c",
            Some(r#"A["a;%% #92;b@c"]"#),
        ),
        (
            r#"A["\%% \a@x"]"#,
            "A",
            r"\%% \a@xy",
            Some(r##"A["#92;%% #92;a@xy"]"##),
        ),
    ]);
}

/// What is typed beside a part that stays must not become a part of it, nor two parts one.
#[test]
fn new_signs_beside_old_ones_mean_nothing() {
    check(&[
        ("A[\"a#b\"]", "A", "a#35;b", Some("A[\"a#35;35;b\"]")),
        (
            "A[\"a#9829 b;\"]",
            "A",
            "a#9829b;",
            Some("A[\"a#35;9829b;\"]"),
        ),
        ("A[\"a & lt;\"]", "A", "a &lt;", Some("A[\"a &amp;lt;\"]")),
        ("A[\"&copy a\"]", "A", "&copya", Some("A[\"&amp;copya\"]")),
        ("A[\"a < b>\"]", "A", "a <b>", Some("A[\"a &lt;b>\"]")),
        ("A[\"a <b c\"]", "A", "a <b c>", Some("A[\"a &lt;b c>\"]")),
        (
            "A[\"<!-- a>b\"]",
            "A",
            "<!-- a>b -->",
            Some("A[\"&lt;!-- a>b -->\"]"),
        ),
        (
            "A[\"a <b <c\"]",
            "A",
            "a <b <c>",
            Some("A[\"a &lt;b &lt;c>\"]"),
        ),
        ("A[\"$ a$\"]", "A", "$$a$$", Some("A[\"$$a$$\"]")),
        ("A[\"$$#92;nu$\"]", "A", "$$\\nu$$", Some("A[\"$$\\nu$$\"]")),
        (
            "A[\"$$\\nu$$ a\"]",
            "A",
            "$$\\nu$$ ab",
            Some("A[\"$$\\nu$$ ab\"]"),
        ),
        (
            "A[\"$$\\nu$$ a\"]",
            "A",
            "$$\\nu$ a",
            Some("A[\"$$#92;nu$ a\"]"),
        ),
        ("A[\"a\\nb\"]", "A", "a\nb$$c$$", Some("A[\"a<br>b$$c$$\"]")),
        // Mermaid before 11.17 takes a third `$` into the formula, and draws nothing then.
        ("A[\"$$x$$\"]", "A", "$$x$$$", None),
        ("A[\"$$x$$\"]", "A", "$$x$$ $", Some("A[\"$$x$$ $\"]")),
        ("A[\"$$$$\"]", "A", "$$$$$", None),
        ("A[\"$$xx$$\"]", "A", "$$x$x$$", None),
        ("A[\"$$xx$$\"]", "A", "$$x$ $$", None),
        ("A[\"$$a b$$\"]", "A", "$$a\\$b$$", Some("A[\"$$a\\$b$$\"]")),
        (
            "A[\"$$a b$$\"]",
            "A",
            "$$\\text{a $x$ b}$$",
            Some("A[\"$$\\text{a $x$ b}$$\"]"),
        ),
        ("A[$$$x$$ a]", "A", "$$$x$$ ab", Some("A[$$$x$$ ab]")),
        ("A[$$$x$$ a]", "A", "$$$x$$", Some("A[$$$x$$]")),
        ("A[\"$$x$$$ a\"]", "A", "$$x$$$ a $$y$$$", None),
        ("A[\"$$x$$\"]", "A", "$$$x$$", None),
        ("A[\"$$$x$$ a\"]", "A", "$$$x$$ b", Some("A[\"$$$x$$ b\"]")),
        ("A[\"$$x$$$ a\"]", "A", "$$x$$$ b", Some("A[\"$$x$$$ b\"]")),
        ("A[a-b]", "A", "a--b", Some("A[\"a--b\"]")),
        ("A[a-x-b]", "A", "a--b", Some("A[\"a--b\"]")),
        ("A[a/b]", "A", "/b", Some("A[\"/b\"]")),
    ]);
}

/// Mermaid takes a `;` at the end of a line away, and nothing changes.
#[test]
fn a_color_and_a_semicolon_at_the_end_of_the_line() {
    check(&[
        (
            "A[One]; style A fill:#f00;",
            "A",
            "Two",
            Some("A[Two]; style A fill:#f00;"),
        ),
        (
            "A[One]; ",
            "A",
            "style:\"a\"",
            Some("A[\"style:#quot;a#quot;\"]; "),
        ),
        ("A[One]", "A", "style:\"a\"", None),
        // It takes one for each of the two words, so the next one is that of the text.
        ("A[One];", "A", "style classDef:\"a\"", None),
    ]);
}

/// Between `$$`, Mermaid gives all signs to TeX as they are, and there `#92;` is an error.
#[test]
fn texts_with_a_formula() {
    check(&[
        ("A[One]", "A", r"$$\neq$$", Some(r#"A["$$\neq$$"]"#)),
        (
            r#"A["$$\neq$$"]"#,
            "A",
            r"$$\neq$",
            Some(r#"A["$$#92;neq$"]"#),
        ),
        (
            "A[One]",
            "A",
            "$$\\nu$$ C:\\new\n\\",
            Some(r#"A["$$\nu$$ C:#92;#8203;new<br>#92;#8203;"]"#),
        ),
        (
            "A[One]",
            "A",
            "$$x\n\\nu$$",
            Some(r#"A["$$x<br>#92;#8203;nu$$"]"#),
        ),
        (
            "A[One]",
            "A",
            r#"$$a_1$$ "b" < $$x$"#,
            Some(r#"A["$$a_1$$ #quot;b#quot; &lt; $$x$"]"#),
        ),
        (
            "A --> B",
            "-",
            r"$$\sqrt{x}$$",
            Some(r#"A -->|"$$\sqrt{x}$$"| B"#),
        ),
        ("A[One]", "A", "$$a & b$$", Some("A[\"$$a & b$$\"]")),
        ("A[One]", "A", "$$a < b$$", None),
        ("A[One]", "A", "$$\"a\"$$", None),
        ("A[One]", "A", "$$#a;$$", None),
        ("A[One]", "A", "$$a &lt; b$$", None),
        ("A[One]", "A", "$$a & b$$\nx", None),
        ("A[One]", "A", "$$a > b$$\nx", None),
        // What was beside the formula before can be there again, though Mermaid minds.
        (
            "A[\"$$a > b$$<br>x\"]",
            "A",
            "$$a > b$$\ny",
            Some("A[\"$$a > b$$<br>y\"]"),
        ),
        (
            r"A[$$\alpha$$ is small]",
            "A",
            r"$$\alpha$$ is big",
            Some(r"A[$$\alpha$$ is big]"),
        ),
        // A `<` that was there does to a formula what a tag does.
        ("A[\"a < b\"]", "A", "$$a > b$$ < b", None),
        (
            "A[\"$$a > b$$ < b\"]",
            "A",
            "$$a > b$$ < c",
            Some("A[\"$$a > b$$ < c\"]"),
        ),
        // YAML makes one of each two.
        (
            "A@{ label: \"x\" }",
            "A",
            r"$$\\neq$$ C:\new",
            Some(r#"A@{ label: "$$\\neq$$ C:#92;new" }"#),
        ),
        // It makes a line break of `\n` before Mermaid looks for a formula.
        (
            r#"A@{ label: "a\nb $$x$$" }"#,
            "A",
            "a\nc $$x$$",
            Some(r#"A@{ label: "a\nc $$x$$" }"#),
        ),
        ("A@{ label: \"x\" }", "A", r"$$\neq$$", None),
        ("A@{ label: \"x\" }", "A", r"$$\\\alpha$$", None),
    ]);
}

/// A comment with a line break is not kept whole, and each of these begins one.
#[test]
fn many_comments_in_each_other_take_no_time() {
    let old = format!("{}<br>-->", "<!--".repeat(200));
    let text = old.replace("<br>", "\n");
    check(&[(
        &format!("A[\"{old} y\"]"),
        "A",
        &format!("{text} z"),
        Some(&format!("A[\"{old} z\"]")),
    )]);
}

/// Mermaid shows a no-break space at the start of a line within the text, and an ideographic one too. It takes away only
/// what is around the whole text.
#[test]
fn a_no_break_space_beside_a_line_break_stays() {
    check(&[
        (
            "A[\"x\u{a0}b\"]",
            "A",
            "x\n\u{a0}b",
            Some("A[\"x<br>\u{a0}b\"]"),
        ),
        (
            "A[\"x<br>\u{a0}b\"]",
            "A",
            "x\n\u{a0}bc",
            Some("A[\"x<br>\u{a0}bc\"]"),
        ),
        (
            "A[\"x\"]",
            "A",
            "x\u{3000}\n \u{a0} y\u{a0}",
            Some("A[\"x\u{3000}<br>\u{a0} y\"]"),
        ),
        ("A[\"x\"]", "A", "\n\u{a0}y", Some("A[\"y\"]")),
        ("A[\"x\"]", "A", " \n y \n\t", Some("A[\"y\"]")),
    ]);
}

/// Before the line breaks at the end it is at the end of the text.
#[test]
fn a_no_break_space_before_the_last_line_breaks_does_not_show() {
    for source in ["x\u{a0}<br><br>", "x\u{a0}<br> <br>"] {
        assert_eq!(shown(source, Site::Marks), "x\n", "{source:?}");
    }
    assert_eq!(shown("x<br>\u{a0}<br><br>", Site::Marks), "x\n\n");
    check(&[(
        "A[x\u{a0}<br><br>]",
        "A",
        "x\nz",
        Some("A[x<br>z\u{a0}<br><br>]"),
    )]);
}

/// They are blanks and control signs, which no new text can have.
#[test]
fn a_control_sign_beside_a_line_break_does_not_show() {
    for sign in ['\t', '\u{b}', '\u{c}', '\u{85}'] {
        let before = format!("A[\"x{sign}<br>{sign}y\"]");
        assert_eq!(shown(&before[2..before.len() - 1], Site::Marks), "x\ny");
        let after = before.replace('y', "yz");
        check(&[(&before, "A", "x\nyz", Some(&after))]);
    }
}

/// What is read of a text, what is written, and what stays of the old one go by one rule for blanks and line breaks.
#[test]
fn each_letter_put_between_blanks_and_line_breaks_leaves_them() {
    const SIGNS: [&str; 5] = ["x", " ", "\u{a0}", "\t", "<br>"];
    let count = SIGNS.len();
    for number in 0..count.pow(5) {
        let signs = (0..5).map(|at| SIGNS[number / count.pow(at) % count]);
        let old = format!("\"y{}\"", signs.collect::<String>());
        let text = shown(&old, Site::Marks);
        for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
            let new = format!("{}z{}", &text[..at], &text[at..]);
            let after = texted(&format!("graph TD\nA[{old}]"), "A", &new);
            let after = after.unwrap_or_else(|refused| panic!("{refused:?}: {new:?} in {old:?}"));
            let after = &after["graph TD\nA[".len()..after.len() - 1];
            let mut rest = after.chars();
            let is_kept = old.chars().all(|sign| rest.any(|own| own == sign));
            // Only the letter comes, and line breaks before it if it is behind the end of what shows.
            let [is, was] = [after, &old].map(|own| own.replace("<br>", "").len());
            assert!(
                is_kept && is == was + 1,
                "{new:?} in {old:?} gave {after:?}"
            );
        }
    }
}

/// The same for a letter that goes, also at the start.
#[test]
fn each_letter_taken_from_between_blanks_and_line_breaks_leaves_them() {
    const SIGNS: [&str; 5] = ["x", " ", "\u{a0}", "\t", "<br>"];
    let count = SIGNS.len();
    for number in 0..count.pow(6) {
        let signs = (0..6).map(|at| SIGNS[number / count.pow(at) % count]);
        let old = format!("\"{}\"", signs.collect::<String>());
        let text = shown(&old, Site::Marks);
        for (at, _) in text.match_indices('x') {
            let new = format!("{}{}", &text[..at], &text[at + 1..]);
            if new.trim().is_empty() {
                continue;
            }
            let after = texted(&format!("graph TD\nA[{old}]"), "A", &new);
            let after = after.unwrap_or_else(|refused| panic!("{refused:?}: {new:?} in {old:?}"));
            let after = &after["graph TD\nA[".len()..after.len() - 1];
            let mut rest = old.chars();
            let is_kept = after.chars().all(|sign| rest.any(|own| own == sign));
            assert!(is_kept, "{new:?} in {old:?} gave {after:?}");
            // Those that come to be at an end of the text can go with it.
            let (before, behind) = (&text[..at], &text[at + 1..]);
            let is_at_end = behind.trim().is_empty();
            let is_first = before.trim().is_empty();
            let is_in_first_line = is_first && !before.contains('\n');
            for (sign, can_go) in [
                ("\u{a0}", is_at_end || is_in_first_line),
                ("<br>", is_at_end || is_first),
            ] {
                let [is, was] = [after, &old].map(|own| own.matches(sign).count());
                assert!(
                    is == was || can_go,
                    "{sign:?}: {new:?} in {old:?} gave {after:?}"
                );
            }
        }
    }
}

#[test]
fn a_line_with_a_no_break_space_at_the_start_stays() {
    check(&[
        (
            "A[\"<br>\u{a0}x<br>b\"]",
            "A",
            "\n\u{a0}\nb",
            Some("A[\"<br>\u{a0}<br>b\"]"),
        ),
        (
            "A[\"<br>x\u{a0}<br>b\"]",
            "A",
            "\n\u{a0}\nb",
            Some("A[\"<br>\u{a0}<br>b\"]"),
        ),
        (
            "A[\"<br><br>x\u{a0}<br>b\"]",
            "A",
            "\n\n\u{a0}\nb",
            Some("A[\"<br><br>\u{a0}<br>b\"]"),
        ),
        ("A[One]", "A", "\n\u{a0}\n b", Some("A[b]")),
    ]);
}
