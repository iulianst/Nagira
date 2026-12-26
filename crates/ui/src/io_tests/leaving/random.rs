//! The same in random orders, compared with a model of what the user allowed.

use std::collections::{HashSet, VecDeque};

use proptest::prelude::*;

use super::*;
use crate::io::Done;
use crate::links::open::follow;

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
    /// On the window.
    Drop(usize),
    Close,
    Quit,
    Answer(usize),
    /// Another program writes the shown file, and the watcher may tell so.
    Outside(bool),
    /// Another program makes the shown file one that cannot be read, and the watcher does not tell.
    Garble,
    /// Another program deletes a file that is not shown.
    Vanish(usize),
    /// The file worker ends one job.
    Work,
    /// What it found reaches the app.
    Arrive,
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
        1 => Just(Event::Quit),
        5 => (0..3usize).prop_map(Event::Answer),
        2 => any::<bool>().prop_map(Event::Outside),
        1 => Just(Event::Garble),
        1 => (0..3usize).prop_map(Event::Vanish),
        5 => Just(Event::Work),
        5 => Just(Event::Arrive),
    ]
}

/// What the app has to respect.
struct Model {
    files: Vec<PathBuf>,
    /// The text that the latest answer let go, and the file it was for, if it was for another one.
    let_go: Option<(String, Option<PathBuf>)>,
    /// Every text that was in a file after a job, since another program can write over what was saved.
    written: HashSet<String>,
    /// What the worker found and the app does not know yet.
    found: VecDeque<Done>,
    /// The file that was asked for last, unless something else came of it.
    wanted: Option<PathBuf>,
    /// The app may have ended, a file is gone or cannot be read, or one was dropped on a question: nothing certain
    /// comes of it.
    is_unclear: bool,
    /// Whether the watcher told of each change by another program, and none came during a save (known issue 121).
    is_told: bool,
    /// How many texts were made, so that each is another one.
    texts: usize,
}

impl Model {
    fn next_text(&mut self) -> String {
        self.texts += 1;
        format!("{}.", self.texts)
    }

    /// The user or the system does `event`.
    fn happens(&mut self, s: &mut State, tx: &mut Tx, event: &Event) {
        // A dialog covers the window.
        let is_covered = s.dialog.is_some();
        match event {
            Event::Type if !is_covered => {
                let text = self.next_text();
                if let Some(doc) = &mut s.doc {
                    doc.set_caret(doc.text().len());
                    doc.paste(&text);
                }
            }
            Event::Undo | Event::Redo if !is_covered => {
                if let Some(doc) = &mut s.doc {
                    let is_undo = matches!(event, Event::Undo);
                    if is_undo { doc.undo() } else { doc.redo() }
                }
            }
            Event::Save if !is_covered && s.doc.is_some() => {
                self.let_go = None;
                edits::save(s, tx);
            }
            Event::Open(which) if !is_covered => {
                let path = self.files[*which].clone();
                self.wanted = Some(path.clone());
                edits::leave_or_run(s, tx, Next::Open(path));
            }
            Event::Follow(which) if !is_covered && s.doc.is_some() => {
                let path = self.files[*which].clone();
                let name = path.file_name().expect("a name").to_string_lossy();
                follow(s, &name, tx);
                self.wanted = Some(path.clone());
            }
            Event::Drop(which) => {
                let path = self.files[*which].clone();
                self.is_unclear |= is_covered;
                drop_open(s, std::slice::from_ref(&path), tx);
                self.wanted = Some(path);
            }
            Event::Close if !is_covered => {
                if let Some(path) = s.shown_path().map(Path::to_path_buf) {
                    self.wanted = None;
                    edits::leave_or_run(s, tx, Next::Close(path));
                }
            }
            Event::Quit => {
                self.wanted = None;
                self.is_unclear = true;
                edits::quit_request(s, tx);
            }
            Event::Answer(which) => self.answer(s, tx, *which),
            Event::Outside(is_told) => {
                let Some(path) = s.shown_path().map(Path::to_path_buf) else {
                    return;
                };
                fs::write(&path, self.next_text()).expect("it writes");
                let is_saving = s.doc.as_ref().is_some_and(Document::is_saving);
                self.is_told &= *is_told && !is_saving;
                if *is_told {
                    edits::apply_disk(s, load_file(&path).expect("it loads"));
                }
            }
            Event::Garble => {
                if let Some(path) = s.shown_path() {
                    fs::write(path, [0xff]).expect("it writes");
                    self.is_unclear = true;
                }
            }
            Event::Vanish(which) => {
                let path = &self.files[*which];
                if s.shown_path() != Some(path) {
                    let _ = fs::remove_file(path);
                    self.is_unclear = true;
                }
            }
            Event::Work => {
                self.found.extend(io::end_one_held(s));
                let texts = self.files.iter().map(fs::read_to_string);
                self.written.extend(texts.flatten());
            }
            Event::Arrive => {
                if let Some(done) = self.found.pop_front() {
                    io::apply(s, tx, done);
                }
            }
            _ => {}
        }
    }

    fn answer(&mut self, s: &mut State, tx: &mut Tx, which: usize) {
        let (answers, next) = match &s.dialog {
            Some(Dialog::Prompt(Prompt::Unsaved(next))) => (
                [Answer::Save, Answer::Discard, Answer::Cancel],
                Some(next.clone()),
            ),
            Some(Dialog::Prompt(Prompt::Changed(next))) => (
                [Answer::Overwrite, Answer::Reload, Answer::Cancel],
                next.clone(),
            ),
            _ => return close_dialog(s),
        };
        let answer = answers[which];
        let target = match (answer, &next) {
            (Answer::Discard, Some(Next::Open(path) | Next::Follow(path, _))) => {
                Some(Some(path.clone()))
            }
            // After a reload the leave that waited can come at once.
            (Answer::Discard | Answer::Reload, _) => Some(None),
            _ => None,
        };
        self.let_go = target.and_then(|target| Some((unsaved_text(s)?.1, target)));
        // Only what the question was about can still happen.
        self.wanted = match next {
            Some(Next::Open(path) | Next::Follow(path, _)) if answer != Answer::Cancel => {
                Some(path)
            }
            _ => None,
        };
        edits::answer(s, tx, answer);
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
        if let Some(Dialog::Prompt(Prompt::Unsaved(Next::Open(_) | Next::Follow(..)))) = &s.dialog {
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

fn run(name: &str, events: &[Event]) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("nagira-leaving-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).expect("a folder");
    let files = ["a.md", "b.md", "c.md"].map(|file| {
        let path = dir.join(file);
        fs::write(&path, file).expect("it writes");
        open_files::resolve(&path)
    });
    let mut model = Model {
        files: files.to_vec(),
        let_go: None,
        written: HashSet::new(),
        found: VecDeque::new(),
        wanted: None,
        is_unclear: false,
        is_told: true,
        texts: 0,
    };
    let mut rt = Runtime::new(opened(&files[0]), view, (900.0, 700.0), env());
    io::hold(&mut rt.state);
    let mut result = Ok(());
    rt.update(|s, tx| {
        for event in events {
            let is_edit = matches!(event, Event::Type | Event::Undo | Event::Redo);
            let before = unsaved_text(s).filter(|_| !is_edit);
            model.happens(s, tx, event);
            result = model.check(s, before);
            // Edits that are let go for a quit leave no document, and the app ends.
            let has_ended = s.doc.is_none() && s.active.is_some();
            if result.is_err() || has_ended {
                return;
            }
        }
        // All work ends, and then nothing waits any more.
        for _ in 0..100 {
            let before = unsaved_text(s);
            model.happens(s, tx, &Event::Work);
            model.happens(s, tx, &Event::Arrive);
            result = model.check(s, before);
            if result.is_err() {
                return;
            }
        }
        if model.is_unclear {
            return;
        }
        let is_done = s.loading.is_none() && !s.doc.as_ref().is_some_and(Document::is_saving);
        if !is_done {
            result = Err("something waits for ever".to_owned());
        } else if s.dialog.is_none()
            && let Some(path) = &model.wanted
            && s.shown_path() != Some(path)
        {
            result = Err(format!("{path:?} is not shown"));
        } else if s.dialog.is_none()
            && model.is_told
            && unsaved_text(s).is_none()
            && let (Some(path), Some(doc)) = (s.shown_path(), &s.doc)
            && fs::read_to_string(path).ok().as_deref() != Some(doc.text())
        {
            result = Err(format!("{:?} is not what the file has", doc.text()));
        }
    });
    result
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn unsaved_edits_go_only_when_the_user_lets_them(
        events in prop::collection::vec(event(), 1..25),
    ) {
        prop_assert_eq!(run("random", &events), Ok(()));
    }
}
