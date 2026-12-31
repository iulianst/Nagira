//! Reads the folder of a scenario, gives its steps their times, and starts the app.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rune::rune_json::{self, Value, json};

use crate::folder::test_folder;

/// When the first step is, in seconds on the clock of the run.
const FIRST_STEP: f64 = 0.5;

/// How long after a step the next one is.
const STEP: f64 = 0.25;

/// How long after a letter of a text the next one is typed, as Rune does it.
const LETTER: f64 = 0.035;

/// How long the app runs after the last step.
const REST: f64 = 0.5;

/// How long a frame of the run is. A step waits in the frame before it.
const FRAME: f64 = 1.0 / 60.0;

/// How long a run may take on the clock of the computer.
const LIMIT: Duration = Duration::from_secs(60);

/// How often a run is asked whether it has ended.
const LOOK: Duration = Duration::from_millis(10);

/// What each run finds in its config folder, so that it is the same on every computer.
const SETTINGS: &str = "theme = dark\naccent = blue\nlanguage = en-US\nweb-images = off\n";

/// What the folder of a scenario has.
pub struct Scenario {
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    /// Events of a script of Rune, without their times.
    pub steps: Vec<Value>,
}

/// Where the scenarios are.
pub fn scenarios_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/scenarios")
}

/// The folder of the scenario whose test is `name`.
pub fn folder_of(name: &str) -> PathBuf {
    scenarios_folder().join(name.replace('_', "-"))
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
        let steps = steps_of(&text).unwrap_or_else(|fault| panic!("{}: {fault}", path.display()));
        Self {
            before: read(&folder.join("before.md")),
            after: read(&folder.join("after.md")),
            steps,
        }
    }
}

/// The steps in the text of a `scenario.json`, or what is wrong with it.
fn steps_of(text: &str) -> Result<Vec<Value>, String> {
    let json = rune_json::parse_owned(text).map_err(|error| error.to_string())?;
    let fields = json.as_object().ok_or("no object")?;
    let is_unknown = |name: &&String| !["about", "steps"].contains(&name.as_str());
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
    Ok(steps.to_vec())
}

/// The steps with their times, and when the last one ends.
fn timed(steps: &[Value]) -> (Vec<Value>, f64) {
    let mut end = FIRST_STEP - STEP;
    let steps = steps.iter().map(|step| {
        let mut step = step.clone();
        let start = end + STEP;
        end = start + LETTER * letters(&step) as f64;
        step["t"] = start.into();
        step
    });
    (steps.collect(), end)
}

/// When a step with its time is.
fn start(step: &Value) -> f64 {
    step["t"].as_f64().expect("a time")
}

/// How many letters a step types.
fn letters(step: &Value) -> usize {
    let text = step.get("text").and_then(Value::as_str);
    text.map_or(0, |text| text.chars().count())
}

/// Has the app open a file with `before`, do `steps` and save. Returns the saved file. Before each step and at the end,
/// the clock of the run stands still until the app has nothing left to do. Panics with what the app wrote to stderr if it
/// fails or writes no tree.
pub fn run(before: &[u8], steps: &[Value]) -> Vec<u8> {
    let folder = test_folder("scenario");
    let file = |name: &str| folder.join(name);
    let write = |path: &Path, bytes: &[u8]| fs::write(path, bytes).expect("a file of the run");
    write(&file("doc.md"), before);
    let save = json!({ "type": "key", "name": "s", "cmd": true });
    let (steps, end) = timed(&[steps, &[save]].concat());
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
        .args(["--at", &(end + REST).to_string(), "--settle"])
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
    let status = ended(app.spawn().expect("the app starts"));
    let log = String::from_utf8_lossy(&read(&file("log.txt"))).into_owned();
    let Some(status) = status else {
        panic!("the app did not end in {LIMIT:?}\n{log}");
    };
    assert!(status.success(), "the app failed: {status}\n{log}");
    assert!(file("tree.json").exists(), "the app wrote no tree\n{log}");
    read(&file("doc.md"))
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
