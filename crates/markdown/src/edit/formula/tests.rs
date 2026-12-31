use nagira_core::newline::dominant;

use super::super::{CellSpot, insert_on_row};
use super::*;
use crate::pieces::split;

const D: Signs = Signs::Dollar;
const DD: Signs = Signs::Dollars;

/// What is done with the one formula of a text.
struct Page {
    text: String,
}

/// What comes of an edit: the text, the caret in it, the change and the TeX that the document has.
#[derive(Debug)]
struct Made {
    text: String,
    caret: usize,
    range: (u32, u32),
    now: Option<String>,
    kept: Kept,
}

impl Made {
    fn new(text: &str, edited: Edited, now: Option<String>) -> Self {
        let (made, caret) = edited.made.apart_at(text, edited.caret);
        Self {
            text: made.apply(text).expect("the range fits"),
            caret: caret as usize,
            range: (made.range.start, made.range.end),
            now,
            kept: edited.kept,
        }
    }
}

impl Page {
    /// Calls `act` with the first formula of the text.
    fn with<T>(&self, act: impl FnOnce(FormulaSpot<'_>) -> T) -> T {
        let split = split(&self.text);
        let at = |piece| Spot {
            text: &self.text,
            ending: dominant(&self.text),
            split: &split,
            piece,
        };
        let mut act = Some(act);
        for piece in 0..split.pieces.len() {
            if let Some(grid) = Grid::of(&self.text, &split.pieces[piece]) {
                for cell in grid.cells() {
                    if let Some(spot) = FormulaSpot::new(at(piece), Some((&grid, cell)), 0) {
                        return act.take().expect("called once")(spot);
                    }
                }
            } else if let Some(spot) = FormulaSpot::new(at(piece), None, 0) {
                return act.take().expect("called once")(spot);
            }
        }
        panic!("no formula in {:?}", self.text);
    }

    /// Writes `tex`, with the caret at its end.
    fn write(&self, first: Option<Signs>, tex: &str) -> Option<Made> {
        self.with(|spot| match spot.write(first, tex, tex.len()) {
            Written::Edited { edited, now, .. } => Some(Made::new(&self.text, edited, Some(now))),
            Written::Emptied(edited) => Some(Made::new(&self.text, edited, None)),
            Written::Refused => None,
        })
    }
}

fn page(text: &str) -> Page {
    Page {
        text: text.to_owned(),
    }
}

#[test]
fn the_document_after_an_edit() {
    let cases = [
        (
            "> $$\n> a\n> $$\n",
            "ab",
            "> $$\n> ab\n> $$\n",
            (8, 9),
            "ab",
        ),
        ("$$\na\n$$", "a\n", "$$\na\n$$", (4, 4), "a"),
        ("$$a$$", "a\n", "$$a$$", (3, 3), "a"),
        ("$$\na\nb\n$$", "b", "$$\nb\n$$", (3, 5), "b"),
        ("$x$", "x ", "$x$", (2, 2), "x"),
        ("$x$", "x y", "$x y$", (2, 2), "x y"),
        ("$a+b$", "a+", "$a+$", (3, 4), "a+"),
        ("$`x`$s", "xy", "$`xy`$s", (3, 3), "xy"),
        (
            "- $$\n  a\n  $$\n",
            "a\n+ b",
            "- $$\n  a + b\n  $$\n",
            (8, 9),
            "a + b",
        ),
        ("$$a$$", "a\nb", "$$a\nb$$", (3, 3), "a\nb"),
        (
            "$$\n  a\n    b\n$$",
            "  a\n    bc",
            "$$\n  a\n    bc\n$$",
            (12, 13),
            "  a\n    bc",
        ),
        ("$x$", "xs$", "$`xs$`$", (1, 2), "xs$"),
        ("$` x `$", "xy", "$` xy `$", (4, 4), "xy"),
        (
            "```math\na\n```",
            "a\nb",
            "```math\na\nb\n```",
            (9, 9),
            "a\nb",
        ),
        ("```math\na\n```", "", "```math\n\n```", (8, 9), ""),
        (
            "> ```math\n> a\n> b\n> ```",
            "ab",
            "> ```math\n> ab\n> ```",
            (13, 16),
            "ab",
        ),
    ];
    for (text, tex, wanted, range, now) in cases {
        let page = page(text);
        let first = page.with(|spot| spot.signs());
        let first = if text.starts_with("$`x") {
            Some(D)
        } else {
            first
        };
        let made = page
            .write(first, tex)
            .unwrap_or_else(|| panic!("{tex:?} in {text:?}"));
        assert_eq!(made.text, wanted, "{tex:?} in {text:?}");
        assert_eq!(made.now.as_deref(), Some(now), "{tex:?} in {text:?}");
        assert_eq!(made.range, range, "{tex:?} in {text:?}");
    }
}

#[test]
fn what_waits_does_not_join_lines_nor_get_lost() {
    // The last line has a `\` that waits, and the edit is above it.
    let made = page("$$x\nd\n+\ny$$").write(Some(DD), "x\n-\nd\n+\ny\\");
    let made = made.expect("it works");
    assert_eq!(made.text, "$$x -\nd\n+\ny$$");
    // A comment would take the line that waits along.
    for waits in ["$", "\\"] {
        let tex = format!("a\n- b % c\n{waits}");
        let written = page("$$a$$").with(|spot| spot.write(Some(DD), &tex, tex.len()));
        let Written::Edited { now, shown, .. } = written else {
            panic!("{written:?}");
        };
        assert_eq!(now, "a - b % c");
        let wanted = format!("a - b % c\n{waits}");
        let caret = wanted.len();
        assert_eq!(shown, Some((wanted, caret)));
    }
}

#[test]
fn spaces_that_are_not_read_are_not_shown() {
    for (text, tex, caret, after, shown) in [
        (
            "10. $$x\ny$$",
            "x\n y",
            3,
            "10. $$x\n y$$",
            Some(("x\ny", 2)),
        ),
        (
            ">a $$x\n>y$$",
            "x\n y",
            3,
            ">a $$x\n> y$$",
            Some(("x\ny", 2)),
        ),
        ("$$x\ny$$", "x\n y", 3, "$$x\n y$$", None),
        ("$$x + b$$", " + b", 0, "$$ + b$$", None),
        ("> $$x\n> y$$", "x\n  y", 4, "> $$x\n>   y$$", None),
    ] {
        let page = page(text);
        let written = page.with(|spot| spot.write(Some(DD), tex, caret));
        let Written::Edited {
            edited,
            now,
            shown: is,
        } = written
        else {
            panic!("{written:?} in {text:?}");
        };
        let is = is.as_ref().map(|(tex, caret)| (&**tex, *caret));
        assert_eq!(is, shown, "{text:?}");
        assert_eq!(now, shown.map_or(tex, |(tex, _)| tex), "{text:?}");
        assert_eq!(Made::new(text, edited, None).text, after);
    }
    // The caret is behind the space, where the TeX of its line starts.
    let edited = page(">$x \\| y$").with(|spot| match spot.write(Some(D), "x \\\n y", 4) {
        Written::Edited { edited, .. } => edited,
        other => panic!("{other:?}"),
    });
    let made = Made::new(">$x \\| y$", edited, None);
    assert_eq!((&*made.text, made.caret), (">$x \\\n> y$", 8));
}

#[test]
fn a_last_line_of_spaces_beside_backticks_stays() {
    for (text, wanted) in [
        ("$` x\n `$", "$` xy\n `$"),
        ("> $` x\n>  `$", "> $` xy\n>  `$"),
        ("- $` x\n   `$", "- $` xy\n   `$"),
    ] {
        let page = page(text);
        assert_eq!(page.with(|spot| spot.tex().to_owned()), " x", "{text:?}");
        let first = page.with(|spot| spot.signs());
        let made = page.write(first, " xy").expect("it works");
        assert_eq!(made.text, wanted, "{text:?}");
    }
}

#[test]
fn a_line_keeps_its_start_when_a_line_break_above_it_goes() {
    for (text, tex, wanted) in [
        ("- $$x\n\tyy\n\tab$$", "x\n\tb", "- $$x\n\tb$$"),
        ("10) $$x\n\tyy\n\tab$$", "x\nb", "10) $$x\n\tb$$"),
        ("> $$x\nyy\n>ab$$", "x\nb", "> $$x\nb$$"),
        // What waits at the end does not make it another line.
        ("> $$x\n y\n>z$$", "x\nz\\", "> $$x\n>z$$"),
        ("> $$x\n> y\nz$$", "x\nz$", "> $$x\nz$$"),
        ("- $$x\n  y\n\tz$$", "x\n\tz\\", "- $$x\n\tz$$"),
    ] {
        let made = page(text).write(Some(DD), tex).expect("it works");
        assert_eq!(made.text, wanted, "{tex:?} in {text:?}");
    }
}

#[test]
fn a_line_above_the_first_one_gets_the_line_ending_of_the_document() {
    let made = page("a $$\rx\n$$ b")
        .write(Some(DD), "q\nx")
        .expect("it works");
    assert_eq!(made.text, "a $$\rq\nx\n$$ b");
}

#[test]
fn a_cr_that_meets_an_lf_does_not_move_the_caret() {
    let text = "a\n  ``` math\nk  \r  k  \r+\n  a|b\n  ``` ";
    let tex = "k  \nk  \n\na|b";
    let edited = page(text).with(|spot| match spot.write(None, tex, 9) {
        Written::Edited { edited, .. } => edited,
        other => panic!("{other:?}"),
    });
    let made = Made::new(text, edited, None);
    let after = page(&made.text);
    assert_eq!(after.with(|spot| spot.at(made.caret as u32)), 9);
    assert_eq!(made.caret, 27, "{:?}", made.text);
}

#[test]
fn the_line_endings_of_the_document_are_written() {
    for ending in ["\r\n", "\r"] {
        let page = page(&"> $$\n> a\n> $$\n".replace('\n', ending));
        let made = page.write(Some(DD), "a\nb").expect("it works");
        assert_eq!(made.text, "> $$\n> a\n> b\n> $$\n".replace('\n', ending));
    }
}

#[test]
fn an_empty_formula_goes() {
    for (text, wanted) in [
        ("a **$x$** b", "a  b"),
        ("a $x*y$ b*", "a  b*"),
        (
            "| a | b |\n|---|---|\n| $x$ | c |",
            "| a | b |\n|---|---|\n|  | c |",
        ),
    ] {
        for tex in ["", " ", "\\", "\n"] {
            let made = page(text).write(Some(D), tex).expect("it goes");
            assert_eq!(
                (&*made.text, made.now),
                (wanted, None),
                "{tex:?} in {text:?}"
            );
        }
    }
}

#[test]
fn a_pipe_in_a_cell_has_a_backslash() {
    let table = page("| a |\n|---|\n| $a$ |");
    let made = table.write(Some(D), "a|").expect("it works");
    assert_eq!(made.text, "| a |\n|---|\n| $a\\|$ |");
    let table = page(&made.text);
    assert_eq!(table.with(|spot| spot.tex().to_owned()), "a|");
    let made = table.write(Some(D), "a|\\|\nb").expect("it works");
    assert_eq!(made.text, "| a |\n|---|\n| $a\\|\\\\| b$ |");
}

#[test]
fn each_place_of_the_tex_is_in_the_document() {
    let texts = [
        "a $é+b$ c",
        "> $$\n> ab\n>  c\n> $$\n",
        "- a\n\n  $$x\ny$$",
        "$` x `$",
        "| a | b |\n|---|---|\n| c | d \\| $a\\|b$ |",
        "> ```math\n> a\n>\n>  b\n> ```",
        "```math\n```",
    ];
    for text in texts {
        page(text).with(|spot| {
            let tex = spot.tex().to_owned();
            let ends = (0..=tex.len()).filter(|&at| tex.is_char_boundary(at));
            for at in ends {
                let place = spot.place(at);
                assert_eq!(spot.at(place), at, "{at} in {text:?}");
                let (here, there) = (
                    tex[at..].chars().next(),
                    text[place as usize..].chars().next(),
                );
                let is_same = here == there || here == Some('|') && there == Some('\\');
                let is_end = here.is_none() || here == Some('\n');
                assert!(is_same || is_end, "{at} in {text:?} is at {place}");
            }
            let range = spot.range();
            assert_eq!((spot.at(0), spot.at(range.end + 5)), (0, tex.len()));
        });
    }
}

#[test]
fn enter_writes_a_line_only_where_lines_can_be() {
    let table = "| a |\n|---|\n| $$a$$ |";
    for (text, first, wanted) in [
        ("$$a$$", Some(DD), true),
        ("$`a`$s", Some(DD), true),
        ("$a$", Some(D), false),
        ("# $$a$$", Some(DD), false),
        (table, Some(DD), false),
        ("```math\na\n```", None, true),
    ] {
        assert_eq!(
            page(text).with(|spot| spot.has_lines(first)),
            wanted,
            "{text:?}"
        );
    }
}

#[test]
fn the_caret_is_where_it_is_asked_for() {
    for ending in ["\n", "\r\n", "\r"] {
        for text in [
            "> $$\n> a+c\n> $$",
            "> ```math\n> a+c\n> ```",
            "$$a+c$$",
            "- a\n  $$a+c$$",
        ] {
            let page = page(&text.replace('\n', ending));
            let first = page.with(|spot| spot.signs());
            let tex = "a+x\ny+c";
            for at in 0..=tex.len() {
                let edited = page.with(|spot| match spot.write(first, tex, at) {
                    Written::Edited { edited, .. } => edited,
                    other => panic!("{other:?}"),
                });
                let made = Made::new(&page.text, edited, None);
                let after = Page { text: made.text };
                let caret = after.with(|spot| spot.at(made.caret as u32));
                let place = after.with(|spot| spot.place(at));
                assert_eq!((caret, place), (at, made.caret as u32), "{text:?}");
            }
        }
    }
}

/// Types a comma where the caret is after a formula went, or in an empty document, and puts a formula in its place.
fn new_formula(text: &str, caret: usize, kept: &Kept, first: Signs, tex: &str) -> Written {
    let split = split(text);
    let ending = dominant(text);
    let caret = caret as u32;
    let at = ByteRange::new(caret, caret);
    let comma = match Spot::find(text, ending, &split, caret) {
        None => insert_on_row(text, ending, &split, caret, ",", kept),
        Some(spot) => match Grid::of(text, spot.piece()) {
            None => insert(spot, at, ",", kept),
            Some(grid) => {
                let cell = grid.cell_at(caret).expect("it is in a cell");
                CellSpot::new(spot, &grid, cell).insert(at, ",", kept)
            }
        },
    };
    let comma = comma.expect("a comma can be typed");
    write_new(text, ending, &split, &comma, first, tex, tex.len())
}

#[test]
fn a_formula_comes_back() {
    let texts = [
        ("a **$x$** b", D, "y"),
        ("a\n$x$\nb", D, "y"),
        ("$x$ b", D, "y"),
        ("a $x$", D, "y"),
        ("- $x$", D, "y"),
        ("- [ ] $x$\n- b", D, "y"),
        ("# $x$", D, "y"),
        ("> $$\n> x\n> $$\n", DD, "\ny\n"),
        ("a\n\n$$\nx\n$$\n\nb", DD, "\ny\n"),
        ("- a\n\n  $$x$$\n", DD, "y"),
        ("a $`x`$s", D, "y"),
        ("| a | b |\n|---|---|\n| $x$ | c |", D, "y"),
        ("| a | b |\n|---|---|\n| c\\|$x$ | c |", D, "y"),
    ];
    for ending in ["\n", "\r\n", "\r"] {
        for (text, signs, tex) in texts {
            let text = text.replace('\n', ending);
            let gone = page(&text).write(Some(signs), "").expect("it goes");
            assert_eq!(gone.now, None);
            let written = new_formula(&gone.text, gone.caret, &gone.kept, signs, tex);
            let Written::Edited { edited, now, .. } = written else {
                panic!("{written:?} in {:?}", gone.text);
            };
            let made = Made::new(&gone.text, edited, Some(now));
            assert_eq!(made.text, text.replace('x', "y"));
            assert_eq!(made.now.as_deref(), Some("y"));
            // The caret is behind the TeX.
            let place = page(&made.text).with(|spot| spot.at(made.caret as u32));
            assert_eq!(place, 1, "{text:?}");
        }
    }
}

#[test]
fn a_new_formula_waits_for_its_first_sign() {
    let written = |text: &str, first, tex: &str| {
        let written = new_formula(text, text.len(), &Kept::default(), first, tex);
        match written {
            Written::Edited { edited, .. } => Made::new(text, edited, None).text,
            Written::Emptied(edited) => {
                assert_eq!(Made::new(text, edited, None).text, text);
                "waits".to_owned()
            }
            Written::Refused => "refused".to_owned(),
        }
    };
    assert_eq!(written("", DD, "x"), "$$x$$");
    assert_eq!(written("", DD, "\\"), "waits");
    assert_eq!(written("a", D, "x"), "a$`x`$");
    assert_eq!(written("a\n\n", DD, "x"), "a\n\n$$x$$");
    assert_eq!(written("a ` b ", D, "\\text{`c'}"), "refused");
}

#[test]
fn a_formula_beside_others_gives_them_other_signs() {
    let put_in = |text: &str, at, tex| {
        let written = new_formula(text, at, &Kept::default(), D, tex);
        let Written::Edited { edited, now, .. } = written else {
            panic!("{written:?} in {text:?}");
        };
        assert_eq!(now, tex, "{text:?}");
        let made = Made::new(text, edited, None);
        (made.text, made.caret)
    };
    let is = |text: &str, at, after: &str, caret| {
        assert_eq!(put_in(text, at, "y"), (after.to_owned(), caret), "{text:?}");
    };
    is("$x$", 3, "$`x`$$`y`$", 8);
    is("$x$", 0, "$`y`$$`x`$", 3);
    is("a $x$$`z`$", 5, "a $`x`$$`y`$$`z`$", 10);
    is(
        "| a |\n|---|\n| $x$ |",
        17,
        "| a |\n|---|\n| $`x`$$`y`$ |",
        22,
    );
    is("$x$ and $z$", 3, "$`x`$$`y`$ and $z$", 8);
}

#[test]
fn a_formula_in_a_label_is_not_changed() {
    let end = "\n\n[$x$]: u\n[a $x$]: u\n[a $y$]: v\n[a]: w";
    let write = |text: &str, tex: &str| {
        let made = page(&[text, end].concat()).write(None, tex)?;
        made.text.strip_suffix(end).map(str::to_owned)
    };
    for text in [
        "[a $x$]",
        "[a $x$][]",
        "**[$x$]**",
        "> # [$x$]",
        "| [$x$] |\n|---|",
    ] {
        for tex in ["y", "X", "x+1", ""] {
            assert_eq!(write(text, tex), None, "{text:?} {tex:?}");
        }
        assert_eq!(write(text, "x").as_deref(), Some(text));
    }
    let is = |text: &str, wanted: &str| assert_eq!(write(text, "y").as_deref(), Some(wanted));
    is("[$x$][a $x$]", "[$y$][a $x$]");
    is("[$x$](v)", "[$y$](v)");
    is("[$x$!]", "[$y$!]");
    is("$x$[$x$]", "$y$[$x$]");
}

#[test]
fn a_space_beside_backticks_goes_if_no_form_has_it() {
    let text = "$`` %`a ``$\u{e9}$`x`$";
    let made = page(text).write(None, "%`a\n+").expect("a form");
    assert_eq!(made.text, "$``%`a\n+``$\u{e9}$`x`$");
}

/// The parts of the TeX only take the sign, and the line that is empty then would end the formula.
#[test]
fn the_only_sign_of_a_line_takes_its_line_along() {
    use crate::tex::{Deletion, Tex, delete};

    for (text, sign, after) in [
        ("$$\na\nb\nc\n$$", 'b', "$$\na\nc\n$$"),
        ("$$\na\nb\nc\n$$", 'a', "$$\nb\nc\n$$"),
        ("$$\na\nb\nc\n$$", 'c', "$$\na\nb\n$$"),
        (
            "> $$\r\n> a\r\n> b\r\n> c\r\n> $$",
            'b',
            "> $$\r\n> a\r\n> c\r\n> $$",
        ),
        ("- $a\n  b\n  c$", 'b', "- $a\n  c$"),
        ("```math\na\nb\nc\n```", 'b', "```math\na\n\nc\n```"),
    ] {
        let tex = page(text).with(|spot| spot.tex().to_owned());
        let read = Tex::read(&tex).expect("plain TeX");
        let behind = tex.find(sign).expect("the sign") as u32 + 1;
        let mut places = read.places();
        let place = places.find(|place| place.at == behind).expect("a place");
        let Deletion::Edited(edited) = delete(&tex, &read, place, false) else {
            panic!("{sign} stays in {text:?}");
        };
        let tex = edited.made.apply(&tex).expect("the range fits");
        let first = page(text).with(|spot| spot.signs());
        let made = page(text).write(first, &tex).expect("the signs hold it");
        assert_eq!(made.text, after, "{sign} of {text:?}");
    }
}
