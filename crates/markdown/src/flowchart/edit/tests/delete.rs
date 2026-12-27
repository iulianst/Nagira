//! What goes with a box or an arrow, byte for byte.

use std::fmt::Write;

use super::*;
use crate::flowchart::End;

/// The part that is deleted: the box with this name, or an arrow by the names of its ends.
fn part_of(chart: &Chart, own: &str) -> ChartPart {
    let Some((from, to)) = own.split_once('>') else {
        return part(chart, own);
    };
    let name = |end| match end {
        End::Box(number) => Some(&*chart.boxes()[number as usize].name),
        End::Subgraph(number) => chart.subgraphs()[number as usize].name.as_deref(),
    };
    let mut arrows = chart.arrows().iter();
    let own = arrows.position(|own| (name(own.from), name(own.to)) == (Some(from), Some(to)));
    ChartPart::Arrow(own.expect("an arrow between them") as u32)
}

/// `code` without `own`.
fn without(code: &str, own: &str) -> Result<String, Refused> {
    let chart = read(code, &LIMITS).unwrap_or_else(|unread| panic!("{unread:?}: {code:?}"));
    let action = Action::Delete(part_of(&chart, own));
    let changed = change(code, &chart, &action, &LIMITS)?;
    assert_eq!(changed.part, None);
    let after = apply(code, &changed.changes).expect("changes in order");
    assert_eq!(
        read(&after, &LIMITS).as_ref(),
        Ok(&changed.chart),
        "{after}"
    );
    Ok(after)
}

/// Checks rows with the lines below `graph TD`, what is deleted, and the lines after that.
#[track_caller]
fn check(rows: &[(&str, &str, &str)]) {
    for (before, own, after) in rows {
        let code = |lines: &str| format!("graph TD\n{lines}");
        assert_eq!(
            without(&code(before), own),
            Ok(code(after)),
            "{own} of {before}"
        );
    }
}

#[test]
fn what_goes() {
    check(&[
        ("A --> B --> C\nstyle B fill:#eee", "B", "A\nC"),
        ("A[One]\n", "A", ""),
        ("B\nA\nA --> A", "A", "B"),
        ("A\nA --> A\n", "A", ""),
        (
            "A & B & C --> D\nlinkStyle 2 x",
            "B>D",
            "A & B & C\nA --> D\nC --> D\nlinkStyle 1 x",
        ),
        (
            "A & B & C --> D\nlinkStyle 2 x",
            "B",
            "A & C --> D\nlinkStyle 1 x",
        ),
        (
            "A --> B\nclass A,B hot\nclick B \"u\"",
            "B",
            "A\nclass A hot",
        ),
        ("A --> B\n%% note\nB --> C", "B", "A\n%% note\nC"),
        ("A --> B --> C", "A>B", "A\nB --> C"),
        ("A --> B\nB --> C", "A>B", "A\nB --> C"),
        ("A & B & C --> D", "B>D", "A & B & C\nA --> D\nC --> D"),
        ("A e1@--> B\ne1@{ animate: true }", "A>B", "A\nB"),
        ("A[One] --> B\nlinkStyle 0 x", "A>B", "A[One]\nB"),
        (
            "A --> s\nsubgraph s\nB\nend",
            "A>s",
            "A\nsubgraph s\nB\nend",
        ),
        (
            "A --> s\nsubgraph s\nB\nend",
            "B",
            "A --> s\nsubgraph s\nend",
        ),
    ]);
    assert_eq!(
        without("graph TD; A --> B; B --> C", "B").as_deref(),
        Ok("graph TD; A; C")
    );
    let counted = "graph TD\na.b --> c\nA --> B\nC\nlinkStyle 0 x";
    for own in ["A>B", "A"] {
        assert_eq!(without(counted, own), Err(Refused::Counted));
    }
    // No arrow goes with it.
    assert!(without(counted, "C").is_ok());
}

/// Lines, and more than one statement on a line.
#[test]
fn what_goes_with_a_line() {
    check(&[
        ("A\nB", "B", "A"),
        ("A\nB", "A", "B"),
        ("A\r\n  B;\r\nC\r\n", "B", "A\r\nC\r\n"),
        ("A\rB\rC", "C", "A\rB"),
        ("A; B; C", "A", "B; C"),
        ("A; B; C", "B", "A; C"),
        ("A; B; C;", "C", "A; B;"),
        ("A --> B; B --> C; D", "B", "A; C; D"),
        ("  A --> B --> C\n\n%% end\n", "B", "  A\n  C\n\n%% end\n"),
        ("subgraph s\nA\nend", "A", "subgraph s\nend"),
        ("subgraph s; A; end", "A", "subgraph s; end"),
        // Comments stay.
        ("A; %% x; B", "A", "; %% x; B"),
        ("A; %% x; B", "B", "A; %% x"),
        ("C; A; %% x; B", "A", "C; %% x; B"),
        ("A; %% x &amp;; B", "B", "A; %% x &amp;"),
        ("A --> A; %% x; style A x", "A", "%% x"),
        ("B\nA; %% x", "A", "B\n%% x"),
        ("X\nA --> B\ndirection LR; %% n", "A>B", "X\nA\nB\n%% n"),
        // The comment on the next line stays there.
        ("; %% x; A\n\n%% y\nB", "A", "; %% x; \n\n%% y\nB"),
        (
            "%%{init: {}}%% A\n%%{init: {}}%% B",
            "A",
            "%%{init: {}}%% \n%%{init: {}}%% B",
        ),
        // Mermaid refuses a blank behind such marks.
        ("A@{ shape: docs } --> B ;", "B", "A@{ shape: docs };"),
        ("click C call f(); D \nE", "D", "click C call f()\nE"),
        ("subgraph s [T];D ;\nend", "D", "subgraph s [T];\nend"),
    ]);
    for (before, own, after) in [
        ("graph TD; A", "A", "graph TD"),
        ("graph TD; A;\nB", "A", "graph TD;\nB"),
        ("graph TD\nA", "A", "graph TD"),
        ("graph TD; %% x; A", "A", "graph TD; %% x"),
        ("graph TD; A --> B --> C", "A>B", "graph TD; A; B --> C"),
    ] {
        assert_eq!(without(before, own).as_deref(), Ok(after), "{before}");
    }
}

/// What a box says is in one of its mentions, and must not go with another part.
#[test]
fn what_stays_of_the_others() {
    check(&[
        // Its text, its shape, its class or its subgraph is only there.
        (
            "A --> B[Two] --> C\nB --> D",
            "A>B",
            "A\nB[Two] --> C\nB --> D",
        ),
        ("A --> B[Two]\nB --> D", "A>B", "A\nB[Two]\nB --> D"),
        ("A --> B[Two]\nB[Three] --> D", "A>B", "A\nB[Three] --> D"),
        ("A --> B:::hot\nB --> D", "A>B", "A\nB:::hot\nB --> D"),
        (
            "subgraph s\nA --> B\nend\nB --> C",
            "A>B",
            "subgraph s\nA\nB\nend\nB --> C",
        ),
        (
            "s:::hot --> A\nsubgraph s\nB\nend",
            "A",
            "s:::hot\nsubgraph s\nB\nend",
        ),
        // The order of the boxes is that of the drawing.
        ("A --> B\nC\nA --> D", "A>B", "A\nB\nC\nA --> D"),
        // One line is enough for it.
        ("A --> B --> C\nA -->|x| B", "B", "A\nC"),
        ("A --> B --> C\nA -->|x| B\nC --> A", "B", "A\nC --> A"),
        ("A --> B\nB --> C\nC --> A", "A>B", "A\nB --> C\nC --> A"),
        // One arrow of a list, with what is before and behind it.
        (
            "X --> A & B --> C & D --> Y",
            "A>D",
            "X --> A & B\nA --> C\nB --> C & D\nC & D --> Y",
        ),
        (
            "A[One] & B --> C[Two]",
            "A>C",
            "A[One] & B\nB --> C\nC[Two]",
        ),
        ("A & B -->|x| C", "A>C", "A & B\nB -->|x| C"),
        ("A & B --> C & D", "B>D", "A & B\nA --> C & D\nB --> C"),
        (
            "X --> A\nA --> B & C & A --> D",
            "A>B",
            "X --> A\nB & C & A\nA --> C & A\nB & C & A --> D",
        ),
        // C stays before D.
        ("A&B-->C&D", "A>C", "A&B\nC&D\nA --> D\nB -->C & D"),
        // The name of an arrow is that of the last one before it to the first one behind it.
        (
            "A & B e1@--> C\ne1@{ animate: true }",
            "A>C",
            "A & B\nB e1@--> C\ne1@{ animate: true }",
        ),
        (
            "A & B e1@--> C\ne1@{ animate: true }",
            "B>C",
            "A & B\nA --> C",
        ),
        ("A & B e1@--> C\ne1@{ animate: true }", "B", "A --> C"),
        ("A&B & C(x) --> D", "B", "A & C(x) --> D"),
        ("A & B & C --> D", "B", "A & C --> D"),
        // A head must not come to be where a letter touches the line now.
        ("A --- B & oC", "B", "A --- oC"),
        ("A ---B & oC", "B", "A --- oC"),
        // To itself, and twice between the same.
        ("A --> A", "A>A", "A"),
        ("A --> A --> B", "A", "B"),
        ("A -->|x| B\nA -->|y| B", "A>B", "A -->|y| B"),
        // Numbers of arrows that are not there stay.
        (
            "A --> B --> C\nlinkStyle 0,1,7 x\nlinkStyle default y",
            "A>B",
            "A\nB --> C\nlinkStyle 0,7 x\nlinkStyle default y",
        ),
        (
            "A --> B --> C\nlinkStyle 0 x\nlinkStyle 1 y",
            "C",
            "A --> B\nlinkStyle 0 x",
        ),
        // What is no number stays too.
        (
            "A --> B --> C\nlinkStyle 0,default,1 x",
            "A>B",
            "A\nB --> C\nlinkStyle default,0 x",
        ),
        (
            "A --> B --> C\nlinkStyle 0,default,1 x",
            "C",
            "A --> B\nlinkStyle 0,default x",
        ),
        (
            "A --> B\nlinkStyle 0,default x",
            "B",
            "A\nlinkStyle default x",
        ),
        // This line counts only before the first arrow.
        ("A --> B\ndirection LR", "A>B", "A\nB"),
        ("A --> B\ndirection LR\nB --> C", "A", "B --> C"),
        (
            "A --> B --> C\ndirection LR",
            "A>B",
            "A\nB --> C\ndirection LR",
        ),
        // An empty subgraph that stands as a box.
        (
            "subgraph s\nend\nA --> s\nstyle s x",
            "s",
            "subgraph s\nend\nA\nstyle s x",
        ),
        ("subgraph s\nend\nA --> s:::hot", "s", "subgraph s\nend\nA"),
    ]);
}

/// What Mermaid reads in another way than the engine must not change either.
#[test]
fn what_stays_for_mermaid() {
    check(&[
        // `@{ }` leaves the shape that was said before.
        (
            "A(One) --> B\nA@{ label: \"Two\" } --> C",
            "B",
            "A(One)\nA@{ label: \"Two\" } --> C",
        ),
        (
            "A@{ shape: docs } --> B\nA@{ label: \"Two\" }",
            "B",
            "A@{ shape: docs }\nA@{ label: \"Two\" }",
        ),
        // The second arrow with a name has it only once the first one is gone.
        (
            "A e1@--> B\nC e1@--> D\ne1@{ animate: true }\nclass e1 hot",
            "A>B",
            "A\nB\nC e1@--> D",
        ),
        (
            "A e1@--> B\ne1@{ animate: true }\nC e1@--> D",
            "C>D",
            "A e1@--> B\ne1@{ animate: true }\nC\nD",
        ),
        // What is said of a subgraph with the name of an arrow or a box.
        (
            "A s@--> B\nsubgraph s\nC\nend\nclass s hot",
            "A>B",
            "A\nB\nsubgraph s\nC\nend\nclass s hot",
        ),
        (
            "s[One] --> B\nsubgraph s\nC\nend\nclass s hot",
            "s",
            "B\nsubgraph s\nC\nend\nclass s hot",
        ),
        (
            "A --> s\nsubgraph \"s\"\nC\nend\nstyle s x\nclass s hot",
            "s",
            "A\nsubgraph \"s\"\nC\nend\nstyle s x\nclass s hot",
        ),
        (
            "A --> s\nsubgraph \"s\" [T]\nC\nend\nclass s hot",
            "s",
            "A\nsubgraph \"s\" [T]\nC\nend\nclass s hot",
        ),
        // The name in quotes is another one.
        (
            "A --> s\nsubgraph \"the s\"\nC\nend\nclass s hot",
            "s",
            "A\nsubgraph \"the s\"\nC\nend",
        ),
        // A subgraph is in the first one that names it.
        (
            "subgraph t\ns --> A\nC\nend\nsubgraph s\nB\nend",
            "A",
            "subgraph t\ns\nC\nend\nsubgraph s\nB\nend",
        ),
        (
            "subgraph t\ns --> A\nC\nend\nsubgraph \"s\"\nB\nend",
            "A",
            "subgraph t\ns\nC\nend\nsubgraph \"s\"\nB\nend",
        ),
        (
            "subgraph t\ns --> A\ns --> C\nend\nsubgraph s\nB\nend",
            "A",
            "subgraph t\ns --> C\nend\nsubgraph s\nB\nend",
        ),
        (
            "subgraph t\ns:::hot --> A\ns --> A\nC\nend\nsubgraph s\nB\nend",
            "A",
            "subgraph t\ns:::hot\nC\nend\nsubgraph s\nB\nend",
        ),
        // A `style` makes a box too, so C would come before D.
        ("D --> X\nstyle C x\nD\nC", "X", "D\nstyle C x\nD\nC"),
        ("D --> X\nstyle X x\nD\nC", "X", "D\nC"),
        // It needs no name before it.
        ("D --> X\nstyle D x\nD\nC", "X", "style D x\nD\nC"),
        ("B --> D\nstyle B x\nB --> C", "D", "style B x\nB --> C"),
        ("B --> D\nclass B x\nB --> C", "D", "B\nclass B x\nB --> C"),
        // The line below has a `;` that Mermaid takes away, before and after.
        (
            "B\nA[\"my style a:#35;1 b\"]",
            "B",
            "A[\"my style a:#35;1 b\"]",
        ),
    ]);
}

/// Mermaid leaves out what is said of a box before it is there.
#[test]
fn what_is_said_of_a_part_is_behind_its_name() {
    check(&[
        (
            "A --> B\nclass B hot\nB --> C",
            "A>B",
            "A\nB\nclass B hot\nB --> C",
        ),
        (
            "A --> B\nclick B \"u\"\nB --> C",
            "A",
            "B\nclick B \"u\"\nB --> C",
        ),
        ("class B hot\nA --> B\nB --> C", "A", "class B hot\nB --> C"),
        // A `click` can name more than one box.
        ("A --> B\nclick A,B \"u\"", "B", "A\nclick A \"u\""),
        (
            "A --> B\nclick A,B \"u\"\nB --> C",
            "A>B",
            "A\nB\nclick A,B \"u\"\nB --> C",
        ),
        // The same goes for a subgraph up to its end.
        (
            "A --> s\nclass s hot\nsubgraph s\nB\nend",
            "A>s",
            "A\ns\nclass s hot\nsubgraph s\nB\nend",
        ),
        (
            "A --> s\nsubgraph s\nB\nclick s \"u\"\nend",
            "A",
            "s\nsubgraph s\nB\nclick s \"u\"\nend",
        ),
        // Behind its end only if a chain names it later.
        (
            "A --> s\nsubgraph s\nB\nend\nclass s hot\nC --> s",
            "A",
            "s\nsubgraph s\nB\nend\nclass s hot\nC --> s",
        ),
        (
            "A --> s\nsubgraph s\nB\nend\nclass s hot",
            "A",
            "subgraph s\nB\nend\nclass s hot",
        ),
        // Or a `style`.
        (
            "A --> s\nsubgraph s\nB\nend\nclass s hot\nstyle s x",
            "A",
            "s\nsubgraph s\nB\nend\nclass s hot\nstyle s x",
        ),
        (
            "A --> s\nC --> s\nclass s hot\nsubgraph s\nB\nend",
            "A",
            "C --> s\nclass s hot\nsubgraph s\nB\nend",
        ),
        (
            "A --> s\nstyle s x\nsubgraph s\nB\nend\nclass s hot",
            "A",
            "style s x\nsubgraph s\nB\nend\nclass s hot",
        ),
    ]);
}

/// Mermaid 11 does not draw it if the subgraph is empty, and other rules say there when it is. So nothing is changed.
#[test]
fn a_chart_with_an_arrow_from_a_subgraph_to_itself_stays() {
    let codes = [
        "t --> t\nsubgraph t\nX\nend",
        "t --> t\nsubgraph \"t\"\nX\nend",
        "subgraph t\nX --> X\nend\nt --> t",
        "subgraph t\nX\nB\nend\nt --> t",
        "subGraph0 --> subGraph0\nX\nsubgraph one two\nend",
    ];
    for code in codes {
        let code = format!("graph TD\n{code}");
        assert_eq!(without(&code, "X"), Err(Refused::Unwritable), "{code}");
        assert_eq!(texted(&code, "X", "y"), Err(Refused::Unwritable), "{code}");
    }
}

/// The box goes with each chain that names the subgraph, and Mermaid needs one of them for the class or the link.
#[test]
fn a_subgraph_does_not_lose_its_class_with_its_box() {
    let codes = [
        "A --> s\nclass s hot\nsubgraph s\nend",
        // The arrow to itself goes too, which is a fault of another kind.
        "s --> s\nclass s hot\nsubgraph \"s\"\nB\nend\nA",
        // Another class counts then.
        "subgraph t\nC\nend\nclass t x\ns --> t\nclass s hot\nsubgraph \"s\"\nB\nend",
        "A --> s\nstyle A,s x\nclass s hot\nsubgraph s\nend",
        "A --> s\nclass s hot\nsubgraph \"s\"\nB\nend",
        "A --> s\nsubgraph \"s\"\nB\nend\nclass s hot\nstyle s x",
    ];
    for code in codes {
        let code = format!("graph TD\n{code}");
        assert_eq!(without(&code, "s"), Err(Refused::Unwritable), "{code}");
    }
    check(&[
        // With a blank behind the quotes, the subgraph has no name.
        (
            "A --> s\nclass s hot\nsubgraph \"s\" \nB\nend",
            "s",
            "A\nsubgraph \"s\" \nB\nend",
        ),
        // A link shows nothing at a subgraph.
        (
            "A --> s\nclick s \"u\"\nsubgraph s\nend",
            "s",
            "A\nclick s \"u\"\nsubgraph s\nend",
        ),
        // It is lost already, or there without a chain.
        (
            "class s hot\nA --> s\nsubgraph s\nend",
            "s",
            "class s hot\nA\nsubgraph s\nend",
        ),
        (
            "A --> s\nstyle s x\nclass s hot\nsubgraph s\nend",
            "s",
            "A\nstyle s x\nclass s hot\nsubgraph s\nend",
        ),
    ]);
}

/// Mermaid takes some places of a box for the arrow with its name, and gives the name in a list to the first of two places.
#[test]
fn nothing_goes_where_a_name_is_not_clear() {
    let codes = [
        "e1[One]\nA e1@--> B",
        "A e1@--> B\nB --> e1:::hot",
        "A e1@--> B & e1[One]",
        "B & A & B e1@--> C",
        "X --> B & A & B[One] e1@--> C",
    ];
    for code in codes {
        for part in ["A", "B"] {
            let code = format!("graph TD\n{code}");
            assert_eq!(without(&code, part), Err(Refused::Unwritable), "{code}");
        }
    }
    check(&[
        ("A & A & B e1@--> C & C", "A", "B e1@--> C & C"),
        ("e1[One]\nA --> B", "A", "e1[One]\nB"),
    ]);
}

/// Mermaid reads `@{ }` behind the next marks of the same box, if that is its neighbour in a list.
#[test]
fn settings_do_not_come_beside_marks() {
    let code = "graph TD\nA@{ shape: docs } & B & A[One]";
    assert_eq!(without(code, "B"), Err(Refused::Unwritable));
    check(&[
        ("A@{ shape: docs } & B & A", "B", "A@{ shape: docs } & A"),
        (
            "A[One] & B & A@{ shape: docs }",
            "B",
            "A[One] & A@{ shape: docs }",
        ),
        // It is so already.
        (
            "A@{ shape: docs } & A[One] & B",
            "B",
            "A@{ shape: docs } & A[One]",
        ),
    ]);
}

/// The lines above and below a blank one go as whole lines, so in a document the blank one keeps its quote marks.
#[test]
fn a_blank_line_stays_apart() {
    let code = "graph TD\nB\nA[One]\n\nstyle A x";
    let chart = read(code, &LIMITS).expect("a chart");
    let action = Action::Delete(part_of(&chart, "A"));
    let changes = change(code, &chart, &action, &LIMITS)
        .expect("an edit")
        .changes;
    let gone = changes.iter().map(|own| slice(code, own.range));
    assert_eq!(gone.collect::<Vec<_>>(), ["\nA[One]", "\nstyle A x"]);
}

/// An arrow can be the end of a tag, in which Mermaid reads quotes in another way.
#[test]
fn a_tag_does_not_get_longer() {
    let tag = "graph TD\nA[\"<b x\"] --> B[\"y=\"a\"\"]";
    let after = "graph TD\nA[\"<b x\"]\nB[\"y=\"a\"\"]";
    assert_eq!(without(tag, "A>B").as_deref(), Ok(after));
    let ended = format!("{tag}\nC --> D");
    assert_eq!(without(&ended, "A>B"), Err(Refused::Unwritable));
}

/// The best way is tried first, and the text is read once for each.
#[test]
fn a_long_list_is_quick() {
    // Short names, since a line has a limit.
    let letter = |number: u8| char::from(b'a' + number);
    let names = (0..180).map(|number| format!("{}{}", letter(number / 26), letter(number % 26)));
    let code = format!("graph TD\n{} --> Z", names.collect::<Vec<_>>().join(" & "));
    let after = without(&code, "dm>Z").expect("an edit");
    assert_eq!(after.lines().count(), 4);
    let mut code = String::from("graph TD");
    for number in 0..199 {
        write!(code, "\nn{number} --> n{}", number + 1).expect("a line");
    }
    for own in ["n0", "n100", "n199", "n0>n1", "n100>n101"] {
        assert!(without(&code, own).is_ok(), "{own}");
    }
    // Each number changes, many on one line.
    code.push_str(&format!("\nlinkStyle {}1 x", "2,1,".repeat(230)).repeat(20));
    let after = without(&code, "n0").expect("an edit");
    let line = format!("linkStyle {}0 x", "1,0,".repeat(230));
    assert!(after.ends_with(&line));
    // Each statement leaves a box on a line of its own, and each is asked for.
    let code = format!("graph TD\nX --> H{}", "\nX & H".repeat(4_000));
    assert_eq!(without(&code, "X").as_deref(), Ok("graph TD\nH"));
}
