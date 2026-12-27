//! The same in random orders, compared after each event with the table of the plan, and with what the user allowed.
//! Left out are text that is being composed and other dialogs than questions and messages.

use std::collections::{HashSet, VecDeque};

use proptest::prelude::*;

use super::table::{self, Disk, Question, Reply, Table};
use super::*;
use crate::files::LoadRequest;
use crate::io::{Done, Job};
use crate::links::open::follow;
use crate::tests::folder::test_folder;

/// The files, each with its name as its text at the start.
const NAMES: [&str; 3] = ["a.md", "b.md", "c.md"];

/// What happens to the app. A number says which file, or which button.
#[derive(Clone, Debug)]
enum Event {
    Type,
    Undo,
    Redo,
    Save,
    Open(usize),
    /// By a link.
    Follow(usize),
    /// On the window, also while a question is up.
    Drop(usize),
    Close,
    /// Any file of the list, from a menu that can be older than the question.
    CloseListed(usize),
    Quit,
    Answer(usize),
    /// Another program writes or deletes the shown file.
    Outside(What),
    /// The watcher tells that the shown file has changed. That can come late, twice or never, or for nothing.
    Look,
    /// Another program deletes a file that is not shown.
    Vanish(usize),
    /// The file worker ends the first job of a line.
    Work(usize),
    /// The same, but a save fails.
    Fail(usize),
    /// What it found reaches the app.
    Arrive,
}

/// What another program writes.
#[derive(Clone, Copy, Debug)]
enum What {
    New,
    /// What the file had at the start.
    First,
    /// What it has.
    Same,
    /// What cannot be read.
    Garbled,
    Nothing,
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        3 => Just(Event::Type),
        2 => Just(Event::Undo),
        2 => Just(Event::Redo),
        2 => Just(Event::Save),
        2 => (0..3usize).prop_map(Event::Open),
        3 => (0..3usize).prop_map(Event::Follow),
        1 => (0..3usize).prop_map(Event::Drop),
        1 => Just(Event::Close),
        1 => (0..3usize).prop_map(Event::CloseListed),
        1 => Just(Event::Quit),
        5 => (0..3usize).prop_map(Event::Answer),
        4 => outside(),
        4 => Just(Event::Look),
        1 => (0..3usize).prop_map(Event::Vanish),
        6 => (0..4usize).prop_map(Event::Work),
        1 => (0..4usize).prop_map(Event::Fail),
        5 => Just(Event::Arrive),
    ]
}

fn outside() -> impl Strategy<Value = Event> {
    let what = prop_oneof![
        4 => Just(What::New),
        3 => Just(What::First),
        1 => Just(What::Same),
        1 => Just(What::Garbled),
        1 => Just(What::Nothing),
    ];
    what.prop_map(Event::Outside)
}

/// What the app has to respect, whatever the table says.
struct Rules {
    /// The text that the latest answer let go, and the file it was for, if it was for another one.
    let_go: Option<(String, Option<PathBuf>)>,
    /// Every text that was in a file after a job, since another program can write over what was saved.
    written: HashSet<String>,
}

impl Rules {
    /// Notes what the user does to the edits, before it happens.
    fn note(&mut self, s: &State, event: &Event) {
        let is_covered = s.dialog.is_some();
        match event {
            // So does whatever changes the text.
            Event::Save if !is_covered => self.let_go = None,
            Event::Answer(which) => {
                let Some(Dialog::Prompt(prompt)) = &s.dialog else {
                    return;
                };
                let target = match (prompt.answers()[*which], prompt.next()) {
                    // After a reload the leave that waited can come at once.
                    (Answer::Reload, _) => Some(None),
                    (Answer::Discard, next) => {
                        Some(next.and_then(Next::file).map(Path::to_path_buf))
                    }
                    _ => None,
                };
                self.let_go = target.and_then(|target| Some((unsaved_text(s)?.1, target)));
            }
            _ => {}
        }
    }

    /// Checks that the text that was there `before` is on the page or was saved, unless the user let it go.
    fn check(&mut self, s: &State, before: Option<(PathBuf, String)>) -> Result<(), String> {
        let is_shown = |path: &Path, text: &str| {
            s.shown_path() == Some(path) && s.doc.as_ref().is_some_and(|doc| doc.text() == text)
        };
        if let Some((path, text)) = before
            && !is_shown(&path, &text)
            && !self.written.contains(&text)
            && !self.may_lose(s, &text)
        {
            return Err(format!("the edits {text:?} are lost"));
        }
        // A question about another file takes back what was answered before.
        if let Some(Dialog::Prompt(Prompt::Unsaved(next))) = &s.dialog
            && next.file().is_some()
        {
            self.let_go = None;
        }
        Ok(())
    }

    /// Whether the user let `text` go for what is shown now.
    fn may_lose(&self, s: &State, text: &str) -> bool {
        self.let_go.as_ref().is_some_and(|(let_go, target)| {
            let is_target = target
                .as_deref()
                .is_none_or(|path| s.shown_path() == Some(path));
            let_go == text && is_target
        })
    }
}

/// The unsaved text on the page and its file.
fn unsaved_text(s: &State) -> Option<(PathBuf, String)> {
    let doc = s.doc.as_ref().filter(|doc| doc.is_dirty())?;
    Some((s.shown_path()?.to_path_buf(), doc.text().to_owned()))
}

/// The app and the table side by side.
struct Pair {
    files: Vec<PathBuf>,
    table: Table,
    /// What the worker found and the app does not know yet.
    found: VecDeque<Done>,
    /// How many texts were made, so that each is another one.
    texts: usize,
}

impl Pair {
    fn next_text(&mut self) -> String {
        self.texts += 1;
        format!("{}.", self.texts)
    }

    /// The user or the system does `event`, to both.
    fn happens(&mut self, s: &mut State, tx: &mut Tx, event: &Event) {
        // A dialog covers the window.
        let is_free = s.dialog.is_none() && s.doc.is_some();
        match event {
            Event::Type if is_free => {
                let text = self.next_text();
                let doc = s.doc.as_mut().expect("a document");
                doc.set_caret(doc.text().len());
                doc.paste(&text);
                self.table.types(&text);
            }
            Event::Undo if is_free => {
                s.doc.as_mut().expect("a document").undo();
                self.table.undoes();
            }
            Event::Redo if is_free => {
                s.doc.as_mut().expect("a document").redo();
                self.table.redoes();
            }
            Event::Save if is_free => {
                edits::save(s, tx);
                self.table.saves();
            }
            Event::Open(file) if s.dialog.is_none() => {
                edits::leave_or_run(s, tx, Next::Open(self.files[*file].clone()));
                self.table.asks(table::Next::Show {
                    file: *file,
                    by_link: false,
                });
            }
            Event::Follow(file) if is_free => {
                let name = self.files[*file].file_name().expect("a name");
                follow(s, &name.to_string_lossy(), tx);
                self.table.looks_up(*file, true);
            }
            Event::Drop(file) => {
                drop_open(s, &[self.files[*file].clone()], tx);
                self.table.looks_up(*file, false);
            }
            Event::Close if is_free => {
                let path = s.shown_path().expect("a path").to_path_buf();
                let file = self.number_of(&path);
                edits::leave_or_run(s, tx, Next::Close(path));
                self.table.asks(table::Next::Close(file));
            }
            Event::CloseListed(file) if s.index_of(&self.files[*file]).is_some() => {
                edits::leave_or_run(s, tx, Next::Close(self.files[*file].clone()));
                self.table.asks(table::Next::Close(*file));
            }
            Event::Quit => {
                if edits::quit_request(s, tx) == QuitResponse::Quit {
                    s.request.has_quit = true;
                }
                self.table.closes_the_window();
            }
            Event::Answer(which) => self.answers(s, tx, *which),
            Event::Outside(what) => self.is_written(s, *what),
            Event::Look => {
                if let Some(path) = s.shown_path().map(Path::to_path_buf) {
                    s.submit(tx, Job::Load(LoadRequest::look(path)));
                }
                self.table.looks();
            }
            Event::Vanish(file) => {
                let path = &self.files[*file];
                if s.shown_path() != Some(path) {
                    let _ = fs::remove_file(path);
                    self.table.disk[*file] = Disk::Gone;
                }
            }
            Event::Work(line) => {
                self.found.extend(io::take_held(s, *line).map(io::run_here));
                self.table.works(*line, false);
            }
            Event::Fail(line) => {
                self.found
                    .extend(io::take_held(s, *line).map(|job| match job {
                        Job::Save { .. } => job.failed(),
                        _ => io::run_here(job),
                    }));
                self.table.works(*line, true);
            }
            Event::Arrive => {
                if let Some(done) = self.found.pop_front() {
                    io::apply(s, tx, done);
                }
                self.table.hears();
            }
            _ => {}
        }
    }

    fn answers(&mut self, s: &mut State, tx: &mut Tx, which: usize) {
        let Some(Dialog::Prompt(prompt)) = &s.dialog else {
            close_dialog(s);
            self.table.replies(Reply::Cancel);
            return;
        };
        let answer = prompt.answers()[which];
        edits::answer(s, tx, answer);
        self.table.replies(match answer {
            Answer::Save => Reply::Save,
            Answer::Discard => Reply::Discard,
            Answer::Overwrite => Reply::Overwrite,
            Answer::Reload => Reply::Reload,
            Answer::Cancel => Reply::Cancel,
        });
    }

    /// Another program writes or deletes the shown file.
    fn is_written(&mut self, s: &State, what: What) {
        let Some(path) = s.shown_path().map(Path::to_path_buf) else {
            return;
        };
        let file = self.number_of(&path);
        let disk = match (what, &self.table.disk[file]) {
            (What::Same, disk) => disk.clone(),
            (What::First, _) => Disk::Text(NAMES[file].to_owned()),
            (What::New, _) => Disk::Text(self.next_text()),
            (What::Garbled, _) => Disk::Garbled([&[0xff], self.next_text().as_bytes()].concat()),
            (What::Nothing, _) => Disk::Gone,
        };
        match &disk {
            Disk::Text(text) => fs::write(&path, text).expect("it writes"),
            Disk::Garbled(bytes) => fs::write(&path, bytes).expect("it writes"),
            Disk::Gone => {
                let _ = fs::remove_file(&path);
            }
        }
        self.table.disk[file] = disk;
    }

    fn number_of(&self, path: &Path) -> usize {
        let place = self.files.iter().position(|file| file == path);
        place.expect("one of the files")
    }

    fn next_of(&self, next: &Next) -> table::Next {
        match next {
            Next::Show(path) | Next::Open(path) | Next::Follow(path, _) => table::Next::Show {
                file: self.number_of(path),
                by_link: matches!(next, Next::Follow(..)),
            },
            Next::Close(path) => table::Next::Close(self.number_of(path)),
            Next::Quit => table::Next::Quit,
        }
    }

    /// Checks that the app is where the table is.
    fn compare(&self, s: &State) -> Result<(), String> {
        let differs = |what: &str, app: &dyn std::fmt::Debug, table: &dyn std::fmt::Debug| {
            Err(format!("{what}: {app:?}, and in the table {table:?}"))
        };
        let table = &self.table;
        if (s.request.has_quit, table.has_quit) != (false, false) {
            return match (s.request.has_quit, table.has_quit) {
                (true, true) => Ok(()),
                (app, table) => differs("has quit", &app, &table),
            };
        }
        let page = s.doc.as_ref().and_then(|doc| {
            let file = self.number_of(s.shown_path()?);
            Some((file, doc.text(), doc.is_dirty()))
        });
        let expected = table.page.as_ref();
        let expected = expected.map(|page| (page.file, page.text(), page.is_edited()));
        if page != expected {
            return differs("the page", &page, &expected);
        }
        let mut failures = 0;
        let mut dialog = s.dialog.as_ref();
        while let Some(Dialog::Error(failure)) = dialog {
            failures += 1;
            dialog = failure.then.as_deref();
        }
        if failures != table.failures.len() {
            return differs("messages", &failures, &table.failures);
        }
        let question = match dialog {
            Some(Dialog::Prompt(Prompt::Unsaved(next))) => {
                Some(Question::Unsaved(self.next_of(next)))
            }
            Some(Dialog::Prompt(Prompt::Changed(asked))) => Some(Question::Changed {
                next: asked.next.as_ref().map(|next| self.next_of(next)),
                version: match &*asked.version {
                    Seen::Text { text, .. } => Disk::Text(text.clone()),
                    Seen::Other(Some(bytes)) => Disk::Garbled(bytes.clone()),
                    Seen::Other(None) => Disk::Gone,
                },
                is_again: asked.is_again,
            }),
            _ => None,
        };
        if question != table.question {
            return differs("the question", &question, &table.question);
        }
        let listed = s.files.iter();
        let listed = listed.map(|listed| (self.number_of(&listed.file.path), listed.missing));
        let listed: Vec<_> = listed.collect();
        if listed != table.listed {
            return differs("the list", &listed, &table.listed);
        }
        for (path, expected) in self.files.iter().zip(&table.disk) {
            let disk = match fs::read(path) {
                Ok(bytes) => String::from_utf8(bytes)
                    .map_or_else(|err| Disk::Garbled(err.into_bytes()), Disk::Text),
                Err(_) => Disk::Gone,
            };
            if disk != *expected {
                return differs("a file", &disk, expected);
            }
        }
        Ok(())
    }
}

thread_local! {
    /// All cases of a test use the same one.
    static FOLDER: PathBuf = test_folder("leaving");
}

fn run(is_watched: bool, events: &[Event]) -> Result<(), String> {
    let dir = FOLDER.with(PathBuf::clone);
    let files = NAMES.map(|file| {
        let path = dir.join(file);
        fs::write(&path, file).expect("it writes");
        open_files::resolve(&path)
    });
    let mut pair = Pair {
        files: files.to_vec(),
        table: Table::new(&NAMES),
        found: VecDeque::new(),
        texts: 0,
    };
    let mut rules = Rules {
        let_go: None,
        // A page whose file is no text for a moment takes what the file had before that, too.
        written: NAMES.map(str::to_owned).into(),
    };
    let mut rt = Runtime::new(opened(&files[0]), view, (900.0, 700.0), env());
    io::hold(&mut rt.state);
    rt.state.watch = is_watched.then(silent_watch);
    pair.table.is_watched = is_watched;
    let mut result = Ok(());
    rt.update(|s, tx| {
        // In the end all work is done, and then nothing waits any more.
        let rest = [Event::Work(0), Event::Arrive];
        for event in events.iter().chain(rest.iter().cycle().take(80)) {
            let is_edit = matches!(event, Event::Type | Event::Undo | Event::Redo);
            let text = |s: &State| s.doc.as_ref().map(|doc| doc.text().to_owned());
            let (old, before) = (text(s), unsaved_text(s).filter(|_| !is_edit));
            rules.note(s, event);
            pair.happens(s, tx, event);
            if is_edit && text(s) != old {
                rules.let_go = None;
            }
            let texts = files.iter().map(fs::read_to_string);
            rules.written.extend(texts.flatten());
            result = pair
                .compare(s)
                .and_then(|()| rules.check(s, before))
                .map_err(|err| format!("after {event:?}: {err}"));
            if result.is_err() || s.request.has_quit {
                return;
            }
        }
        if s.dialog.is_none() && !(s.request.is_empty() && pair.table.is_at_rest()) {
            result = Err(format!("something waits for ever: {:?}", s.request));
        }
    });
    result
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn unsaved_edits_go_only_when_the_user_lets_them(
        is_watched: bool,
        events in prop::collection::vec(event(), 1..25),
    ) {
        prop_assert_eq!(run(is_watched, &events), Ok(()));
    }
}
