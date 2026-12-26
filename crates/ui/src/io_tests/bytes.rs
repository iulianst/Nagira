//! The bytes on the disk in random orders: files with and without a BOM and with all line endings, changed by other
//! programs, while reads, saves and what the watcher tells are on their way. Known issue 120 is left out: a save that is
//! forgotten after Discard.

use std::collections::HashSet;

use proptest::prelude::*;

use super::*;
use crate::changes::Change;
use crate::io::{Done, Io, Job, Saved};
use crate::links::open::follow;

const BOM: &str = "\u{feff}";
const NAMES: [&str; 3] = ["a.md", "b.md", "c.md"];

/// What happens. A number says which file, button, place or kind of content.
#[derive(Clone, Copy, Debug)]
enum Event {
    Type(usize),
    Break(usize),
    Undo,
    Redo,
    Save,
    Open(usize),
    Follow(usize),
    Drop(usize),
    Close,
    Quit,
    Answer(usize),
    /// Another program writes the shown file, also what it had at the start, or deletes it.
    Outside(usize),
    /// The watcher reads the shown file, if it changed.
    Look,
    /// The app takes what the worker and the watcher found.
    Poll,
    /// The worker does one job.
    Work,
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        4 => (0..99usize).prop_map(Event::Type),
        1 => (0..99usize).prop_map(Event::Break),
        2 => Just(Event::Undo),
        1 => Just(Event::Redo),
        4 => Just(Event::Save),
        1 => (0..3usize).prop_map(Event::Open),
        2 => (0..3usize).prop_map(Event::Follow),
        1 => (0..3usize).prop_map(Event::Drop),
        1 => Just(Event::Close),
        1 => Just(Event::Quit),
        5 => (0..3usize).prop_map(Event::Answer),
        3 => (0..7usize).prop_map(Event::Outside),
        3 => Just(Event::Look),
        5 => Just(Event::Poll),
        5 => Just(Event::Work),
    ]
}

/// The text in `bytes`, and whether a BOM is before it.
fn decode(bytes: &[u8]) -> (String, bool) {
    let text = String::from_utf8(bytes.to_vec()).expect("it is text");
    match text.strip_prefix(BOM) {
        Some(rest) => (rest.to_owned(), true),
        None => (text, false),
    }
}

/// Whether `new` is `old` with one of `puts` put in.
fn is_insertion(old: &str, new: &str, puts: &[&str]) -> bool {
    puts.iter().any(|put| {
        let is_here = |at: usize| new[..at] == old[..at] && new[at + put.len()..] == old[at..];
        new.len() == old.len() + put.len() && new.match_indices(put).any(|(at, _)| is_here(at))
    })
}

struct Model {
    files: Vec<PathBuf>,
    /// What each file had when the app read it, and what the app wrote.
    known: HashSet<(PathBuf, Vec<u8>)>,
    /// What was read and may not be on the page yet.
    read: Vec<(PathBuf, Vec<u8>)>,
    /// What the question was about when the user last chose Overwrite.
    agreed: Option<(PathBuf, Vec<u8>)>,
    /// Every text that was on the page of each file.
    pages: HashSet<(PathBuf, String)>,
    /// The file of a save that was asked for, until it is written or the user is told.
    owed: Option<PathBuf>,
    /// The shown file changed since the watcher looked.
    is_news: bool,
    has_ended: bool,
    texts: usize,
}

impl Model {
    fn content(&mut self, kind: usize) -> Vec<u8> {
        self.texts += 1;
        let n = self.texts;
        let text = match kind {
            0 => format!("{n}\nx\n"),
            1 => format!("{BOM}{n}\r\nx\r\n"),
            2 => format!("{n}\r\nx\ny\rz"),
            3 => format!("{BOM}{n}\r\r\n \t \n\n"),
            _ => format!("{BOM}{BOM}{n}"),
        };
        text.into_bytes()
    }

    fn page(s: &State) -> Option<(PathBuf, String)> {
        let text = s.doc.as_ref()?.text().to_owned();
        Some((s.shown_path()?.to_path_buf(), text))
    }

    fn work(&mut self, s: &mut State) -> Result<(), String> {
        let Io::Held(held) = &s.io else {
            return Ok(());
        };
        let job = match held.lock().expect("held jobs").first() {
            Some(Job::Save {
                path, overwrite, ..
            }) => Some((path.clone(), *overwrite)),
            Some(Job::Load(request)) => Some((request.path.clone(), false)),
            _ => None,
        };
        let before = job.as_ref().and_then(|(path, _)| fs::read(path).ok());
        let done = io::end_one_held(s);
        let is_written = matches!(
            &done,
            Some(Done::Saved {
                outcome: Saved::Written,
                ..
            })
        );
        s.done.lock().expect("the inbox").extend(done);
        let Some((path, is_overwrite)) = job else {
            return Ok(());
        };
        if let Some(before) = &before {
            self.read.push((path.clone(), before.clone()));
        }
        if !is_written {
            return if fs::read(&path).ok() == before {
                Ok(())
            } else {
                Err(format!("{path:?} was written by no save"))
            };
        }
        let after = fs::read(&path).map_err(|err| err.to_string())?;
        let (text, has_bom) = decode(&after);
        if let Some(before) = before {
            let seen = (path.clone(), before.clone());
            let is_agreed = is_overwrite && self.agreed.as_ref() == Some(&seen);
            if !is_agreed && !self.known.contains(&seen) {
                return Err(format!("{:?} was written over", decode(&before)));
            }
            if !is_overwrite && decode(&before).1 != has_bom {
                return Err(format!("the BOM of {before:?} changed"));
            }
        }
        if !self.pages.contains(&(path.clone(), text)) {
            return Err(format!("{after:?} was never on the page"));
        }
        self.known.insert((path.clone(), after));
        self.owed = self.owed.take().filter(|owed| *owed != path);
        self.is_news |= s.shown_path() == Some(path.as_path());
        Ok(())
    }

    fn look(&mut self, s: &State) {
        let Some(path) = s.shown_path().filter(|_| std::mem::take(&mut self.is_news)) else {
            return;
        };
        let path = path.to_path_buf();
        let change = match load_file(&path) {
            Ok(loaded) => {
                let bytes = fs::read(&path).expect("it reads");
                self.read.push((path.clone(), bytes));
                Change::Read { path, loaded }
            }
            Err(_) => Change::Gone(path),
        };
        *s.changes.lock().expect("the change") = Some(change);
    }

    fn edit(&mut self, s: &mut State, at: usize, is_break: bool) -> Result<(), String> {
        self.texts += 1;
        let typed = format!("{}.", self.texts);
        let Some(doc) = &mut s.doc else {
            return Ok(());
        };
        let old = doc.text().to_owned();
        let is_place = |at: &usize| {
            let is_in_break = old[..*at].ends_with('\r') && old[*at..].starts_with('\n');
            !is_in_break
        };
        let places = (0..=old.len()).filter(|at| old.is_char_boundary(*at) && is_place(at));
        let places: Vec<usize> = places.collect();
        doc.set_caret(places[at % places.len()]);
        if is_break {
            doc.insert_line_break();
        } else {
            doc.paste(&typed);
        }
        let puts = if is_break {
            &["\r\n", "\n", "\r"][..]
        } else {
            &[typed.as_str()]
        };
        if is_insertion(&old, doc.text(), puts) {
            Ok(())
        } else {
            Err(format!("{old:?} became {:?}", doc.text()))
        }
    }

    fn happens(&mut self, s: &mut State, tx: &mut Tx, event: Event) -> Result<(), String> {
        let is_free = s.dialog.is_none() && s.doc.is_some();
        match event {
            Event::Work => self.work(s)?,
            Event::Look => self.look(s),
            Event::Poll => {
                crate::poll(s, 0.0, tx);
            }
            Event::Outside(kind) => {
                let Some(path) = s.shown_path() else {
                    return Ok(());
                };
                if kind == 5 {
                    let _ = fs::remove_file(path);
                } else if kind == 6 {
                    let first = self.read.iter().find(|(read, _)| read == path);
                    let (_, bytes) = first.expect("it was read at the start");
                    fs::write(path, bytes).expect("it writes");
                } else {
                    fs::write(path, self.content(kind)).expect("it writes");
                }
                self.is_news = true;
            }
            Event::Type(at) if is_free => self.edit(s, at, false)?,
            Event::Break(at) if is_free => self.edit(s, at, true)?,
            Event::Undo if is_free => s.doc.as_mut().expect("a document").undo(),
            Event::Redo if is_free => s.doc.as_mut().expect("a document").redo(),
            Event::Save if is_free => {
                // One that waits for another save writes the text that is there then.
                let is_now = |doc: &Document| doc.is_dirty() && !doc.is_saving();
                if s.doc.as_ref().is_some_and(is_now) {
                    self.owed = s.shown_path().map(Path::to_path_buf);
                }
                edits::save(s, tx);
            }
            Event::Open(file) if s.dialog.is_none() => {
                edits::leave_or_run(s, tx, Next::Open(self.files[file].clone()));
            }
            Event::Follow(file) if is_free => follow(s, NAMES[file], tx),
            Event::Drop(file) => drop_open(s, &[self.files[file].clone()], tx),
            Event::Close if is_free => {
                let path = s.shown_path().expect("a path").to_path_buf();
                edits::leave_or_run(s, tx, Next::Close(path));
            }
            Event::Quit => self.has_ended = edits::quit_request(s, tx) == QuitResponse::Quit,
            Event::Answer(which) => {
                let answers = match &s.dialog {
                    Some(Dialog::Prompt(Prompt::Unsaved(_))) => {
                        [Answer::Save, Answer::Discard, Answer::Cancel]
                    }
                    Some(Dialog::Prompt(Prompt::Changed(_))) => {
                        [Answer::Overwrite, Answer::Reload, Answer::Cancel]
                    }
                    _ => {
                        close_dialog(s);
                        return Ok(());
                    }
                };
                // The edits that a waiting save was for can go too.
                self.owed = None;
                if answers[which] == Answer::Overwrite
                    && let Some(Dialog::Prompt(Prompt::Changed(asked))) = &s.dialog
                    && let Seen::Text { text, has_bom } = &*asked.version
                {
                    let bytes = [if *has_bom { BOM } else { "" }, text].concat();
                    let path = s.shown_path().expect("a path").to_path_buf();
                    self.agreed = Some((path, bytes.into_bytes()));
                }
                edits::answer(s, tx, answers[which]);
            }
            _ => {}
        }
        // A quit does what the worker has left, which is not seen here. Only edits can be lost by it.
        let is_saved = !s.doc.as_ref().is_some_and(Document::is_dirty);
        if s.dialog.is_some() || s.request.has_quit && is_saved {
            self.owed = None;
        }
        self.pages.extend(Self::page(s));
        if let (Some(doc), Some(path)) = (&s.doc, s.shown_path()) {
            // What the document says that it saw last is what a save may write over.
            let is_seen = |(file, bytes): &(PathBuf, Vec<u8>)| {
                let (text, has_bom) = decode(bytes);
                file == path && doc.holds(&text, has_bom)
            };
            let seen = self.read.iter().filter(|read| is_seen(read)).cloned();
            self.known.extend(seen);
        }
        Ok(())
    }

    /// Does all that waits, and then compares the page with the file.
    fn end(&mut self, s: &mut State, tx: &mut Tx) -> Result<(), String> {
        for _ in 0..40 {
            for event in [Event::Work, Event::Look, Event::Poll] {
                self.happens(s, tx, event)?;
            }
        }
        if s.dialog.is_none() && !s.request.has_quit && !s.request.is_empty() {
            return Err(format!("something waits for ever: {:?}", s.request));
        }
        if let Some(path) = &self.owed {
            return Err(format!("the save of {path:?} was not made"));
        }
        if s.request.has_quit {
            // Its last save can end after the page was seen for the last time.
            return Ok(());
        }
        let (Some(path), Some(doc)) = (s.shown_path(), &s.doc) else {
            return Ok(());
        };
        let Ok(bytes) = fs::read(path) else {
            return Ok(());
        };
        let (text, has_bom) = decode(&bytes);
        let is_shown = doc.text() == text && doc.holds(&text, has_bom);
        if s.dialog.is_none() && !doc.is_dirty() && !is_shown {
            return Err(format!("{:?} is shown for {bytes:?}", doc.text()));
        }
        Ok(())
    }
}

fn run(start: usize, events: &[Event]) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("nagira-bytes-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("a folder");
    let mut model = Model {
        files: Vec::new(),
        known: HashSet::new(),
        read: Vec::new(),
        agreed: None,
        pages: HashSet::new(),
        owed: None,
        is_news: false,
        has_ended: false,
        texts: 0,
    };
    for (index, name) in NAMES.into_iter().enumerate() {
        let bytes = model.content((start + index) % 5);
        fs::write(dir.join(name), &bytes).expect("it writes");
        let path = open_files::resolve(&dir.join(name));
        model.read.push((path.clone(), bytes));
        model.files.push(path);
    }
    let mut rt = Runtime::new(opened(&model.files[0]), view, (900.0, 700.0), env());
    io::hold(&mut rt.state);
    let mut result = Ok(());
    rt.update(|s, tx| {
        for event in events.iter().chain([&Event::Poll]) {
            result = model.happens(s, tx, *event);
            // Edits that are let go for a quit leave no document, and the app ends.
            let is_let_go = s.doc.is_none() && s.active.is_some();
            if result.is_err() || model.has_ended || is_let_go {
                return;
            }
        }
        result = model.end(s, tx);
    });
    result
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_file_has_only_what_was_saved_and_no_change_is_lost(
        start in 0..5usize,
        events in prop::collection::vec(event(), 1..35),
    ) {
        prop_assert_eq!(run(start, &events), Ok(()));
    }
}
