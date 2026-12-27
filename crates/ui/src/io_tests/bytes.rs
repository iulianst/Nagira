//! The bytes on the disk in random orders: files with and without a BOM and with all line endings, changed by other
//! programs, while reads, saves and what the watcher tells are on their way. Known issue 120 is left out: a save that is
//! forgotten after Discard.

use std::collections::{HashMap, HashSet, VecDeque};

use proptest::prelude::*;

use super::*;
use crate::files::LoadRequest;
use crate::io::{Done, Job, Saved};
use crate::links::open::follow;
use crate::tests::folder::test_folder;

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
    /// Another program writes the shown file, also what it had at the start or what is no text, or deletes it.
    Outside(usize),
    /// The watcher asks for a look at the shown file.
    Look,
    /// The watcher misses that the file has changed.
    Miss,
    /// The app takes what the worker found.
    Poll,
    /// The worker does the first job of a line.
    Work(usize),
    /// The same, but a save fails.
    Fail(usize),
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
        3 => (0..8usize).prop_map(Event::Outside),
        4 => Just(Event::Look),
        1 => Just(Event::Miss),
        5 => Just(Event::Poll),
        6 => (0..4usize).prop_map(Event::Work),
        1 => (0..4usize).prop_map(Event::Fail),
    ]
}

/// The text in `bytes`, and whether a BOM is before it. What is no text becomes one that no page has.
fn decode(bytes: &[u8]) -> (String, bool) {
    let text = String::from_utf8_lossy(bytes).into_owned();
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

/// What the end of a job tells the app.
#[derive(Default)]
struct Arrival {
    /// The number of a save.
    save: Option<u64>,
    /// What the file has.
    seen: Option<(PathBuf, Vec<u8>)>,
}

/// A save that was asked for.
struct Asked {
    number: u64,
    path: PathBuf,
    text: String,
    /// What it may write over: what the app knew of the file then.
    over: Vec<Vec<u8>>,
}

struct Model {
    files: Vec<PathBuf>,
    /// What each file had at the start.
    first: HashMap<PathBuf, Vec<u8>>,
    /// What was found and written, in the order of the inbox, until the app takes it.
    arriving: VecDeque<Arrival>,
    /// What each file was last seen to have.
    last: HashMap<PathBuf, Vec<u8>>,
    /// The last of these that was a text of the document's own.
    own: HashMap<PathBuf, Vec<u8>>,
    /// The saves whose end the app does not know yet.
    asked: Vec<Asked>,
    /// What the question was about when the user last chose Overwrite.
    agreed: Option<(PathBuf, Vec<u8>)>,
    /// Every text that was on the page of each file.
    pages: HashSet<(PathBuf, String)>,
    /// The file of a save that was asked for, until it is written or the user is told.
    owed: Option<PathBuf>,
    /// The shown file changed since the watcher asked for a look.
    is_news: bool,
    /// The watcher missed the latest change.
    has_missed: bool,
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

    fn work(&mut self, s: &State, line: usize, is_failing: bool) -> Result<(), String> {
        let Some(work) = io::take_held(s, line) else {
            return Ok(());
        };
        let (job, save) = match &work {
            Job::Save {
                path,
                overwrite,
                write,
            } => (Some((path.clone(), *overwrite)), Some(write.number)),
            Job::Load(request) => (Some((request.path.clone(), false)), None),
            _ => (None, None),
        };
        let before = job.as_ref().and_then(|(path, _)| fs::read(path).ok());
        let is_failing = is_failing && save.is_some();
        let done = if is_failing {
            // The user is told.
            self.owed = None;
            work.failed()
        } else {
            io::run_here(work)
        };
        let is_written = matches!(
            &done,
            Done::Saved {
                outcome: Saved::Written,
                ..
            }
        );
        s.done.lock().expect("the inbox").push_back(done);
        self.arriving.push_back(Arrival { save, seen: None });
        let Some((path, is_overwrite)) = job else {
            return Ok(());
        };
        let after = fs::read(&path).ok();
        if !is_failing && let Some(arrival) = self.arriving.back_mut() {
            arrival.seen = after.clone().map(|bytes| (path.clone(), bytes));
        }
        if !is_written {
            return if after == before {
                Ok(())
            } else {
                Err(format!("{path:?} was written by no save"))
            };
        }
        let after = after.ok_or("what was written is gone")?;
        let (text, has_bom) = decode(&after);
        if let Some(before) = before {
            let mut asked = self.asked.iter();
            let asked = asked.find(|asked| Some(asked.number) == save);
            if !asked.is_some_and(|asked| asked.over.contains(&before)) {
                return Err(format!("{:?} was written over", decode(&before)));
            }
            if !is_overwrite && decode(&before).1 != has_bom {
                return Err(format!("the BOM of {before:?} changed"));
            }
        }
        if !self.pages.contains(&(path.clone(), text)) {
            return Err(format!("{after:?} was never on the page"));
        }
        self.owed = self.owed.take().filter(|owed| *owed != path);
        self.is_news |= s.shown_path() == Some(path.as_path());
        Ok(())
    }

    /// Notes what the app has taken since the last event, and the saves that it asked for.
    fn learn(&mut self, s: &State, before: Option<(PathBuf, String)>) {
        let taken = self.arriving.len() - s.done.lock().expect("the inbox").len();
        let arrived: Vec<Arrival> = self.arriving.drain(..taken).collect();
        let shown = s.shown_path();
        let mut seen: Vec<_> = self.last.clone().into_iter().collect();
        let mut own: Vec<_> = self.own.clone().into_iter().collect();
        let saves = self.asked.iter();
        let saves: Vec<_> = saves
            .map(|save| (save.path.clone(), save.text.clone()))
            .collect();
        for arrival in arrived {
            self.asked
                .retain(|asked| Some(asked.number) != arrival.save);
            let Some((path, bytes)) = arrival.seen else {
                continue;
            };
            let (text, has_bom) = decode(&bytes);
            // The document says what is its own. That is right only for what was, for what a save writes, and for what
            // the page has now.
            let is_known = |doc: &Document| {
                own.contains(&(path.clone(), bytes.clone()))
                    || saves.contains(&(path.clone(), text.clone()))
                    || doc.text() == text
            };
            let is_own = |doc: &Document| doc.holds(&text, has_bom) && is_known(doc);
            if shown == Some(path.as_path()) && s.doc.as_ref().is_some_and(is_own) {
                self.own.insert(path.clone(), bytes.clone());
                own.push((path.clone(), bytes.clone()));
            }
            self.last.insert(path.clone(), bytes.clone());
            seen.push((path, bytes));
        }
        // An undone edit needs no save when its page is left: the page has what the file was found to have. The question
        // in between can come and go in one poll.
        if let Some((path, text)) = before
            && shown != Some(path.as_path())
            && seen
                .iter()
                .any(|(file, bytes)| *file == path && decode(bytes).0 == text)
        {
            self.owed.take_if(|owed| *owed == path);
        }
        let Io::Held(waiting) = &s.io else {
            return;
        };
        for job in waiting.lock().expect("the lines").jobs() {
            let Job::Save {
                path,
                overwrite,
                write,
            } = job
            else {
                continue;
            };
            if self.asked.iter().any(|asked| asked.number == write.number) {
                continue;
            }
            let is_here = |(file, _): &&(PathBuf, Vec<u8>)| file == path;
            let agreed = self.agreed.as_ref().filter(|_| *overwrite);
            let known = own.iter().chain(agreed).filter(is_here);
            let mut over: Vec<Vec<u8>> = known.map(|(_, bytes)| bytes.clone()).collect();
            // Another save can write first.
            let others = self.asked.iter().filter(|asked| asked.path == *path);
            for bom in ["", BOM] {
                over.extend(
                    others
                        .clone()
                        .map(|asked| [bom, &asked.text].concat().into()),
                );
            }
            self.asked.push(Asked {
                number: write.number,
                path: path.clone(),
                text: write.text.clone(),
                over,
            });
        }
    }

    fn look(&mut self, s: &mut State, tx: &mut Tx) {
        if let Some(path) = s.shown_path().map(Path::to_path_buf) {
            self.is_news = false;
            self.has_missed = false;
            s.submit(tx, Job::Load(LoadRequest::look(path)));
        }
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
        let before = Self::page(s);
        match event {
            Event::Work(line) => self.work(s, line, false)?,
            Event::Fail(line) => self.work(s, line, true)?,
            Event::Look => self.look(s, tx),
            Event::Miss => self.has_missed |= std::mem::take(&mut self.is_news),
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
                    fs::write(path, &self.first[path]).expect("it writes");
                } else if kind == 7 {
                    let bytes = [&[0xff], self.content(0).as_slice()].concat();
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
                {
                    let bytes = match &*asked.version {
                        Seen::Text { text, has_bom } => [if *has_bom { BOM } else { "" }, text]
                            .concat()
                            .into_bytes(),
                        Seen::Other(bytes) => bytes.clone().unwrap_or_default(),
                    };
                    let path = s.shown_path().expect("a path").to_path_buf();
                    self.agreed = Some((path, bytes));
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
        self.learn(s, before);
        self.pages.extend(Self::page(s));
        Ok(())
    }

    /// Does all that waits, and then compares the page with the file.
    fn end(&mut self, s: &mut State, tx: &mut Tx) -> Result<(), String> {
        for _ in 0..40 {
            self.happens(s, tx, Event::Work(0))?;
            if self.is_news {
                self.look(s, tx);
            }
            self.happens(s, tx, Event::Poll)?;
        }
        if s.dialog.is_none() && !s.request.has_quit && !s.request.is_empty() {
            return Err(format!("something waits for ever: {:?}", s.request));
        }
        // What was undone while it was saved needs no save any more.
        let is_undone = |path: &Path| {
            s.shown_path() == Some(path) && s.doc.as_ref().is_some_and(|doc| !doc.is_dirty())
        };
        if let Some(path) = self.owed.as_deref().filter(|path| !is_undone(path)) {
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
        if self.has_missed {
            return Ok(());
        }
        if String::from_utf8(bytes.clone()).is_err() {
            return if doc.is_dirty() {
                Ok(())
            } else {
                Err(format!("{:?} counts as saved in {bytes:?}", doc.text()))
            };
        }
        let (text, has_bom) = decode(&bytes);
        let is_shown = doc.text() == text && doc.holds(&text, has_bom);
        if s.dialog.is_none() && !doc.is_dirty() && !is_shown {
            return Err(format!("{:?} is shown for {bytes:?}", doc.text()));
        }
        Ok(())
    }
}

thread_local! {
    /// All cases of a test use the same one.
    static FOLDER: PathBuf = test_folder("bytes");
}

fn run(start: usize, is_watched: bool, events: &[Event]) -> Result<(), String> {
    let dir = FOLDER.with(PathBuf::clone);
    let mut model = Model {
        files: Vec::new(),
        first: HashMap::new(),
        arriving: VecDeque::new(),
        last: HashMap::new(),
        own: HashMap::new(),
        asked: Vec::new(),
        agreed: None,
        pages: HashSet::new(),
        owed: None,
        is_news: false,
        has_missed: false,
        has_ended: false,
        texts: 0,
    };
    for (index, name) in NAMES.into_iter().enumerate() {
        let bytes = model.content((start + index) % 5);
        fs::write(dir.join(name), &bytes).expect("it writes");
        let path = open_files::resolve(&dir.join(name));
        model.first.insert(path.clone(), bytes);
        model.files.push(path);
    }
    let shown = model.files[0].clone();
    model.own.insert(shown.clone(), model.first[&shown].clone());
    model.last = model.own.clone();
    let mut rt = Runtime::new(opened(&shown), view, (900.0, 700.0), env());
    io::hold(&mut rt.state);
    rt.state.watch = is_watched.then(silent_watch);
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
        is_watched: bool,
        events in prop::collection::vec(event(), 1..35),
    ) {
        prop_assert_eq!(run(start, is_watched, &events), Ok(()));
    }
}
