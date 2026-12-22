# Nagira

A fast, responsive Markdown viewer and editor. It targets Windows, Linux, macOS, Android and iOS, from one Rust
codebase.

The file on disk is the only source of truth. Opening a file and saving it without edits gives back the same bytes,
and an edit changes only the bytes it has to. Nothing is normalized: line endings, the byte-order mark, list markers,
fence styles and table padding stay as you wrote them. See [round-trip fidelity](docs/round-trip-fidelity.md).

> **Status:** early development, not released. The desktop viewer works. Editing and the mobile apps are next.
> See the [roadmap](docs/plans/2026-12-19-development-roadmap.md).

## What works today

- Opens a `.md` file from the command line, from a file dialog, or by dropping it on the window.
- Renders headings, paragraphs, emphasis, strikethrough, inline code, links, nested and ordered lists, block quotes
  (indented, without a bar yet), fenced code blocks, horizontal rules and GFM tables with alignment. Task-list items
  show their text; the checkboxes are not drawn yet. Images show their alt text.
- Zooms text with Ctrl+wheel (or a trackpad pinch), keeping the text at the center of the view in place. Scrolls large
  documents smoothly: only the visible part is laid out.
- Keeps a list of open files in a left panel and reopens them at the next start. A file that is gone stays in
  the list, struck through.
- Reloads the shown file when it changes on disk. If there are unsaved edits, it asks whether to overwrite the
  file, reload it and drop the edits, or cancel.
- **Source Edit** mode, chosen in the document's toolbar, shows and edits the Markdown text. Ctrl+S saves it with
  the file's own bytes.
- Light and dark theme, following the system, with a choice of accent colour.
- Interface languages: English (United States), English (United Kingdom), Español (España) and Français (France).
  The language follows the system, or you pick one in the settings.

Not yet: images as pictures, math, diagrams, find and replace, spellcheck, task-list checkboxes, and WYSIWYG editing
(the Edit mode is listed but greyed out). The mobile apps are spikes, not the viewer.

## Platforms

| Platform | State |
| --- | --- |
| Windows 11 | Desktop app built, tested and timed on the dev PC. |
| Linux (Ubuntu 24.04, WSL2) | Desktop app builds, and its tests pass. Not yet run by hand. The Rune spike ran in a window. |
| macOS | Not yet built or run. The CI job will check it on its first run. |
| Android | The Rune spike (a window and a tap counter) runs on the emulator. The viewer's timings run there too, with `--features measure`. The viewer has no Android shell yet. |
| iOS | Not started. The UI crate is checked for the iOS target. |

## Building and running

You need the Rust toolchain. [rustup](https://rustup.rs) installs the version in `rust-toolchain.toml` the first time
you build. On Windows, the MSVC build tools (C++ workload) are required. On Linux, install the packages the CI
installs:

```sh
sudo apt-get install -y mesa-vulkan-drivers libvulkan1 libxkbcommon-dev libwayland-dev mold pkg-config build-essential \
  libfontconfig1-dev libssl-dev libdbus-1-dev libasound2-dev libudev-dev libx11-dev libxcursor-dev libxrandr-dev \
  libxi-dev libxinerama-dev libgl1-mesa-dev
```

Run the viewer on a file:

```sh
cargo run -p nagira-desktop -- path/to/file.md
```

For a fast build, use `cargo build --release -p nagira-desktop`. The release profile uses link-time optimization and
strips symbols. On Windows the executable links the C runtime statically, so it needs no Visual C++ runtime installed.

The app keeps its settings and open-file list in your configuration folder: `%APPDATA%\Nagira` on Windows,
`~/Library/Application Support/Nagira` on macOS, and `$XDG_CONFIG_HOME/Nagira` (or `~/.config/Nagira`) on Linux.

## Testing and checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

The round-trip corpus in `tests/fixtures/roundtrip` (line endings, byte-order marks, Markdown syntax, malformed
input and a real document) must open and save back to its own bytes; the tests check that and that every file
renders without a panic. The 20,000-line stress document in `tests/fixtures/stress` is the performance fixture.

Timings of the viewer on that document, with the method and the budgets, are in [docs/performance.md](docs/performance.md).

```sh
cargo run --release -p nagira-ui --example measure --features measure
```

CI runs these checks on Windows, Ubuntu and macOS, plus the Android and iOS builds. The workflow is in
[.github/workflows/ci.yml](.github/workflows/ci.yml).

## Building the Android spike

The Android spike needs the Android SDK and NDK (27.2.12479018), a JDK, `kotlinc` on the path, and the Rune CLI
from the pinned Rune commit:

```sh
cargo install --locked --git https://github.com/anomalyco/rune --rev 8a0a7bd74a68ae85f100450e9be3883fde8e5bce rune-cli
rune android build -p nagira-android --abi arm64-v8a
```

Add `--features measure` to print the viewer's timings to logcat when the app starts.

## Repository layout

| Path | What it is |
| --- | --- |
| `crates/core` | Byte-exact loading and saving, BOM and line-ending detection, settings and the open-file list. No UI. |
| `crates/markdown` | Parses Markdown into a block tree keyed by source byte ranges. |
| `crates/render` | Turns the block tree into display items: styled rows, code blocks and tables. No UI. |
| `crates/ui` | The viewer and editor on the Rune UI framework, the file dialog and file watching. |
| `crates/i18n` | The interface catalogs (Fluent) and the language picker's list. |
| `crates/platform` | Placeholder for the mobile document picker. |
| `apps/desktop` | The desktop binary. |
| `apps/android` | The Android spike. |
| `apps/ios` | Placeholder for the iOS project. |
| `spikes/` | Throwaway prototypes from the early risk checks. Not shipped. |
| `tests/fixtures` | The round-trip corpus, the stress document and Markdown test files. |
| `docs/` | Architecture, stack decision, coding rules, specs, plans, measurements and known issues. |

## Documentation

- [Architecture](docs/architecture.md) and the [stack decision](docs/stack-decision.md), with the reasons for each choice.
- [Coding rules](docs/coding-rules.md): how code, tests, commits and documentation are written here.
- [Round-trip fidelity](docs/round-trip-fidelity.md): the rules every editing feature has to keep.
- [Roadmap](docs/plans/2026-12-19-development-roadmap.md), with the specs and plans in `docs/specs/` and `docs/plans/`.
- [Performance](docs/performance.md) and [known issues](docs/known-issues.md).

## Technology

- [Rune](https://github.com/anomalyco/rune) for the user interface and the rendering, pinned to one commit.
- [rune-markdown](https://github.com/anomalyco/rune) for parsing, with byte offsets into the source.
- Fluent for translations, `notify` for file watching, and `sys-locale` for the system language.

## License

Nagira is released under the MIT license. The crates declare it in `Cargo.toml`.
