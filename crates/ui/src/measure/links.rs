//! Times what links cost: the mouse over a paragraph of many, and a jump to a heading.

use std::fmt::Write;
use std::time::Duration;

use nagira_render::reading_items;
use rune::Runtime;

use super::{FRAME_SECONDS, SIZE, elapsed, env, report};
use crate::changes::poll;
use crate::links::open::follow;
use crate::{State, view};

const LINKS: usize = 10_000;
const HEADINGS: usize = 2_000;
const MOVES: u8 = 60;
const JUMPS: usize = 10;
/// How far the mouse goes in a move, in points.
const MOVE: f32 = 7.0;

/// Times a page with a paragraph of 10,000 links and 2,000 headings, and prints the measures.
pub fn run_links() {
    let mut text = "[a](https://a.b/c) ".repeat(LINKS);
    for number in 0..HEADINGS {
        // Nothing can fail in a text of its own.
        let _ = write!(text, "\n\n## Part {number}\n\n");
        text += &"A paragraph with some words.\n\n".repeat(4);
    }
    let mut rt = Runtime::new(State::new(reading_items(&text)), view, SIZE, env());
    rt.poll = Some(poll);
    for _ in 0..3 {
        rt.frame(FRAME_SECONDS);
    }
    let moves: Vec<_> = (0..MOVES)
        .map(|step| {
            let way = f32::from(step) * MOVE;
            elapsed(&mut rt, |rt| {
                rt.pointer_move(SIZE.0 / 4.0 + way, SIZE.1 / 3.0 + way);
            })
        })
        .collect();
    report("a move over a paragraph of 10,000 links", &moves);
    let middle = format!("#part-{}", HEADINGS / 2);
    let jumps: Vec<_> = (0..JUMPS)
        .map(|_| {
            jump(&mut rt, "#");
            jump(&mut rt, &middle)
        })
        .collect();
    report("a jump to a heading in the middle", &jumps);
    if rt.state.dialog.is_some() || rt.state.scroll_y == 0.0 {
        println!("the jump did not get there");
    }
}

/// The time of a click on a link to `dest`, with the frame that shows where it leads.
fn jump(rt: &mut Runtime<State>, dest: &str) -> Duration {
    elapsed(rt, |rt| rt.update(|s, tx| follow(s, dest, tx)))
}
