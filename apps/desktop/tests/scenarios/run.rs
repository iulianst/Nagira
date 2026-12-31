//! Reads the folder of a scenario, gives its steps their times, and starts the app.

use std::fs::{self, File};
use std::iter;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rune::rune_json::{self, Value, json};

use crate::folder::test_folder;

/// When the first step is, in seconds on the clock of the run.
const FIRST_STEP: f64 = 0.5;

/// How long after the end of a step the next one is.
const STEP: f64 = 0.25;

/// How long after a letter of a text the next one is typed, as Rune does it.
const LETTER: f64 = 0.035;

/// How long the app runs after the last step.
const REST: f64 = 0.5;

/// The same for a picture. The caret is there for half a second after an edit, away for the next, and so on. The save
/// comes [`STEP`] after the last edit, so this is in the middle of its second time.
const PICTURE_REST: f64 = 1.0;

/// How long a frame of the run is. A step waits in the frame before it.
const FRAME: f64 = 1.0 / 60.0;

/// How long a run may take on the clock of the computer.
const LIMIT: Duration = Duration::from_secs(60);

/// How often a run is asked whether it has ended.
const LOOK: Duration = Duration::from_millis(10);

/// What each run finds in its config folder, so that it is the same on every computer.
const SETTINGS: &str = "theme = dark\naccent = blue\nlanguage = en-US\nweb-images = off\n";

/// How a document is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Read,
    Edit,
    Source,
}

/// What the folder of a scenario has.
pub struct Scenario {
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    /// Events of a script of Rune, without their times.
    pub steps: Vec<Value>,
    /// The mode after the steps.
    pub ends: Mode,
    /// Whole texts that Edit mode may show though they look like code.
    pub allow: Vec<String>,
}

/// What a run leaves.
pub struct Run {
    /// The file.
    pub saved: Vec<u8>,
    /// The elements on the screen at the end, as Rune writes them.
    pub tree: Value,
    /// What the app and Rune wrote to stderr.
    pub log: String,
}

/// Where the scenarios are.
pub fn scenarios_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/scenarios")
}

/// The name of the scenario whose test is `test`.
pub fn name_of(test: &str) -> String {
    test.replace('_', "-")
}

/// The folder of the scenario whose test is `test`.
pub fn folder_of(test: &str) -> PathBuf {
    scenarios_folder().join(name_of(test))
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

impl Scenario {
    /// Panics with the file and the fault if something is missing, wrong or not known.
    pub fn read(name: &str) -> Self {
        let folder = folder_of(name);
        let path = folder.join("scenario.json");
        let text = String::from_utf8(read(&path)).expect("UTF-8");
        let (steps, ends, allow) =
            fields_of(&text).unwrap_or_else(|fault| panic!("{}: {fault}", path.display()));
        Self {
            before: read(&folder.join("before.md")),
            after: read(&folder.join("after.md")),
            steps,
            ends,
            allow,
        }
    }
}

/// The steps in the text of a `scenario.json`, the mode after them and what that may show, or what is wrong with it.
fn fields_of(text: &str) -> Result<(Vec<Value>, Mode, Vec<String>), String> {
    let json = rune_json::parse_owned(text).map_err(|error| error.to_string())?;
    let fields = json.as_object().ok_or("no object")?;
    let is_unknown = |name: &&String| !["about", "steps", "ends", "allow"].contains(&name.as_str());
    if let Some(name) = fields.iter().map(|(name, _)| name).find(is_unknown) {
        return Err(format!("unknown field `{name}`"));
    }
    let about = json.get("about").and_then(Value::as_str);
    about
        .filter(|about| !about.is_empty())
        .ok_or("`about` is missing")?;
    let steps = json.get("steps").and_then(Value::as_array);
    let steps = steps.ok_or("`steps` is missing")?;
    let is_wrong = |step: &Value| step.as_object().is_none() || step.get("t").is_some();
    if steps.iter().any(is_wrong) {
        return Err("a step is no object or has a time".to_owned());
    }
    let ends = match json.get("ends").map(Value::as_str) {
        None => Mode::Edit,
        Some(Some("read")) => Mode::Read,
        Some(Some("source")) => Mode::Source,
        Some(_) => return Err("`ends` is not `read` or `source`".to_owned()),
    };
    let allow = match json.get("allow") {
        None => Vec::new(),
        // It would be read by no check.
        Some(_) if ends != Mode::Edit => return Err("`allow` is only for Edit mode".to_owned()),
        Some(allow) => {
            let texts = allow.as_array().ok_or("`allow` is no list")?;
            let texts = texts.iter().map(|text| text.as_str().map(str::to_owned));
            texts
                .collect::<Option<_>>()
                .ok_or("`allow` has more than texts")?
        }
    };
    Ok((steps.to_vec(), ends, allow))
}

fn save() -> Value {
    json!({ "type": "key", "name": "s", "cmd": true })
}

/// The steps, a save, and then more undos than the steps can need. `ends` is the mode after the steps.
pub fn undone(steps: &[Value], ends: Mode) -> Vec<Value> {
    let count = steps.iter().map(|step| 1 + letters(step)).sum();
    let undo = json!({ "type": "key", "name": "z", "cmd": true });
    let mut all = steps.to_vec();
    all.push(save());
    if ends == Mode::Read {
        // It has no undo.
        all.push(json!({ "type": "tap", "key": "mode-edit" }));
    }
    all.extend(iter::repeat_n(undo, count));
    all
}

/// The mode that a tree shows. `None` if it shows no document.
pub fn mode_of(tree: &Value) -> Option<Mode> {
    let elements = tree.get("elements").and_then(Value::as_array)?;
    let has = |key: &str| elements.iter().any(|element| element["key"] == key);
    match (has("doc"), has("page"), has("source")) {
        (true, false, false) => Some(Mode::Read),
        (true, true, false) => Some(Mode::Edit),
        (true, false, true) => Some(Mode::Source),
        _ => None,
    }
}

/// The steps with their times, and when the last one ends.
fn timed(steps: &[Value]) -> (Vec<Value>, f64) {
    let mut end = FIRST_STEP - STEP;
    let steps = steps.iter().map(|step| {
        let mut step = step.clone();
        let start = end + STEP;
        end = start + length(&step);
        step["t"] = start.into();
        step
    });
    (steps.collect(), end)
}

/// When a step with its time is.
fn start(step: &Value) -> f64 {
    step["t"].as_f64().expect("a time")
}

/// How long a step takes, with the times that Rune gives it if it names none. It can go on for a moment after that, but
/// for less than [`STEP`].
fn length(step: &Value) -> f64 {
    let seconds = |name: &str, usual: f64| step.get(name).and_then(Value::as_f64).unwrap_or(usual);
    match step.get("type").and_then(Value::as_str) {
        Some("type") => seconds("every", LETTER) * letters(step) as f64,
        Some("double-click" | "double-tap") => seconds("gap", 0.15),
        Some("triple-click") => 2.0 * seconds("gap", 0.15),
        Some("drag" | "resize") => seconds("dur", 0.3),
        Some("scroll") => seconds("dur", 0.2),
        _ => seconds("hold", 0.0),
    }
}

/// How many letters a step types.
fn letters(step: &Value) -> usize {
    let text = step.get("text").and_then(Value::as_str);
    text.map_or(0, |text| text.chars().count())
}

/// Has the app open a file with `before`, do `steps` and save. Before each step and at the end,
/// the clock of the run stands still until the app has nothing left to do. Panics with what the app wrote to stderr if it
/// fails or writes no tree.
pub fn run(before: &[u8], steps: &[Value]) -> Run {
    run_app(before, steps, None)
}

/// As [`run`], and draws the end with the graphics card, as a PNG. Rune starts the card for that one frame, after the
/// wait, and so gives it every image at once: none is still on its way.
pub fn run_with_picture(before: &[u8], steps: &[Value]) -> (Run, Vec<u8>) {
    let picture = test_folder("picture").join("picture.png");
    let run = run_app(before, steps, Some(&picture));
    (run, read(&picture))
}

fn run_app(before: &[u8], steps: &[Value], picture: Option<&Path>) -> Run {
    let folder = test_folder("scenario");
    let file = |name: &str| folder.join(name);
    let write = |path: &Path, bytes: &[u8]| fs::write(path, bytes).expect("a file of the run");
    write(&file("doc.md"), before);
    let (steps, end) = timed(&[steps, &[save()]].concat());
    let rest = picture.map_or(REST, |_| PICTURE_REST);
    // Rune waits where it writes a tree.
    let wait = |step: &Value| (start(step) - FRAME).to_string();
    let waits: Vec<_> = steps.iter().map(wait).collect();
    write(
        &file("steps.json"),
        Value::from(steps).to_string().as_bytes(),
    );
    let config = file("config");
    let settings = if cfg!(target_os = "macos") {
        config.join("Library/Application Support/Nagira")
    } else {
        config.join("Nagira")
    };
    fs::create_dir_all(&settings).expect("a config folder");
    write(&settings.join("settings.txt"), SETTINGS.as_bytes());

    let mut app = Command::new(env!("CARGO_BIN_EXE_nagira-desktop"));
    app.arg(file("doc.md"))
        .arg("--script")
        .arg(file("steps.json"))
        .arg("--tree")
        .arg(file("tree.json"))
        .args(["--tree-at", &waits.join(",")])
        .args(["--at", &(end + rest).to_string(), "--settle"])
        .env("APPDATA", &config)
        .env("LOCALAPPDATA", &config)
        .env("XDG_CONFIG_HOME", &config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        // A file, since a pipe that is full would hold the app.
        .stderr(File::create(file("log.txt")).expect("a log"));
    if cfg!(target_os = "macos") {
        app.env("HOME", &config);
    }
    if let Some(picture) = picture {
        app.arg("--snap").arg(picture);
    }
    let status = ended(app.spawn().expect("the app starts"));
    let log = String::from_utf8_lossy(&read(&file("log.txt"))).into_owned();
    let Some(status) = status else {
        panic!("the app did not end in {LIMIT:?}\n{log}");
    };
    assert!(status.success(), "the app failed: {status}\n{log}");
    assert!(file("tree.json").exists(), "the app wrote no tree\n{log}");
    let tree = String::from_utf8(read(&file("tree.json"))).expect("UTF-8");
    Run {
        saved: read(&file("doc.md")),
        tree: rune_json::parse_owned(&tree).expect("a tree"),
        log,
    }
}

/// The lines of a log that tell of something wrong. Rune's own begin with `rune: `. Those are none, but for a wait that
/// ran out and a panic that Rune caught. Neither is it one that Windows holds the file for now: the app tries again.
pub fn errors(log: &str) -> Vec<&str> {
    let is_error = |line: &&str| {
        let is_own = line.starts_with("rune: ") || line.contains("cannot replace yet");
        !is_own || line.contains("--settle timed out") || line.contains("panicked")
    };
    log.lines().filter(is_error).collect()
}

/// Waits until the app ends. One that takes longer than [`LIMIT`] is ended, for `None`.
fn ended(mut app: Child) -> Option<ExitStatus> {
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        if let Some(status) = app.try_wait().expect("the state of the app") {
            return Some(status);
        }
        thread::sleep(LOOK);
    }
    app.kill().expect("the app is ended");
    app.wait().expect("the app has ended");
    None
}

#[test]
fn steps_get_times() {
    let steps = [
        json!({ "type": "tap", "key": "mode-edit" }),
        json!({ "type": "type", "text": "four" }),
        json!({ "type": "key", "name": "End" }),
    ];
    let (steps, end) = timed(&steps);
    let in_ms = |step: &Value| (start(step) * 1000.0).round();
    let in_ms: Vec<f64> = steps.iter().map(in_ms).collect();
    assert_eq!(in_ms, [500.0, 750.0, 1140.0]);
    assert_eq!((end * 1000.0).round(), 1140.0);
}

#[test]
fn a_step_waits_for_the_end_of_a_gesture() {
    let steps = [
        json!({ "type": "tap", "key": "mode-edit" }),
        json!({ "type": "triple-click", "key": "field-1" }),
        json!({ "type": "type", "text": "x" }),
    ];
    // The third click selects all. Before it, the letter would take the place of one word.
    assert_eq!(run(b"one two\n", &steps).saved, b"x\n");
    let drag = json!({ "type": "drag", "key": "field-1", "dx": 50.0, "dur": 1.0 });
    assert_eq!(length(&drag), 1.0);
}

#[test]
fn undo_goes_past_every_step() {
    let steps = [
        json!({ "type": "tap", "key": "mode-edit" }),
        json!({ "type": "type", "text": "two" }),
    ];
    for (ends, others) in [(Mode::Edit, 3), (Mode::Source, 3), (Mode::Read, 4)] {
        let all = undone(&steps, ends);
        assert_eq!(all[..2], steps);
        let undos = all.iter().rev().take_while(|step| step["name"] == "z");
        assert!(undos.count() >= 5, "{ends:?}");
        assert_eq!(
            all.iter().filter(|step| step["name"] != "z").count(),
            others
        );
    }
}

#[test]
fn another_mode_at_the_end_fails() {
    let tree = |keys: &[&str]| {
        let elements: Vec<_> = keys.iter().map(|key| json!({ "key": *key })).collect();
        json!({ "elements": elements })
    };
    assert_eq!(mode_of(&tree(&["mode-edit", "doc"])), Some(Mode::Read));
    assert_eq!(mode_of(&tree(&["doc", "page"])), Some(Mode::Edit));
    assert_eq!(mode_of(&tree(&["doc", "source"])), Some(Mode::Source));
    for keys in [&["mode-edit"][..], &["page"], &["doc", "page", "source"]] {
        assert_eq!(mode_of(&tree(keys)), None, "{keys:?}");
    }
}

#[test]
fn a_warning_is_an_error() {
    let own = "rune: 134 frames at 60 fps, gpu init 0.0 ms";
    let held = "2026-12-31T00:26:23.035480Z  WARN nagira_platform::file::windows: cannot replace yet: Unable to remove \
                the file to be replaced. (os error 1175); doc.md is open in no program that Windows knows of";
    let warning = "2026-12-31T00:26:23.035480Z  WARN nagira_ui::files: cannot read a file";
    let waited =
        "rune: --settle timed out on frame 29 (t=0.483s) after 10000.2 ms waiting for settle_ready";
    let panicked = "rune: a callback panicked at src/lib.rs:1:1";
    let log = [own, held, warning, waited, panicked].join("\n");
    assert_eq!(errors(&log), [warning, waited, panicked]);
}

#[test]
#[should_panic(expected = "no element with key \"nope\"")]
fn a_missing_element_stops_the_run() {
    run(b"text\n", &[json!({ "type": "tap", "key": "nope" })]);
}
