# Nagira

[![CI](https://github.com/iulianst/Nagira/actions/workflows/ci.yml/badge.svg)](https://github.com/iulianst/Nagira/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A fast Markdown viewer and editor that leaves your files the way you wrote them. Written in Rust, for Windows, Linux,
macOS, Android and iOS from one codebase.

Many Markdown editors reformat a file when they save it. Nagira does not. Opening a file and saving it unchanged gives
back the same bytes, and an edit changes only what it has to: line endings, the byte-order mark, list markers, fence
styles and table padding stay as they were. See [round-trip fidelity](docs/round-trip-fidelity.md).

> **Early development, not released.** The desktop viewer, source editing and editing on the formatted page work, but
> the last one is new. The iOS app is not there yet. Keep a backup or version control for files you care about.

## Features

- Opens a `.md` file from the command line, a file dialog, or by dropping it on the window.
- Renders headings, emphasis, strikethrough, inline code, links, lists, task-list checkboxes, block quotes, fenced
  code blocks, horizontal rules and GFM tables with alignment.
- Follows links to the web, to headings and to other Markdown files when you read a document, and shows where each one
  leads before you click.
- Shows code blocks in colors, for over 180 languages.
- Checks and clears the boxes of task lists with a click, and saves the file.
- Stays smooth on large documents: only the visible part is laid out. Zoom with Ctrl+wheel or a trackpad pinch.
- **Edit** mode edits the formatted page, without showing Markdown symbols. Format text and blocks from the toolbar, the
  context menu or the keyboard.
- Edits tables there too: the text of the cells, rows, columns and whole tables.
- Edits formulas there in their drawing: click one and type. Matrices and chemistry open a line with their LaTeX.
- **Source Edit** mode shows and edits the Markdown text. Ctrl+S saves in both.
- Opens each file in the mode it was last shown in.
- Saves safely: a new file is written and then swapped in, keeping the permissions and attributes of the old one.
- Reloads a file that changes on disk, and asks first if you have unsaved edits.
- Keeps your open files in a side panel and reopens them at the next start.
- Shows images, animated ones too. Those from the web load only when you turn that on in Settings.
- Shows LaTeX formulas and chemistry when you read a document: `$…$`, `$$…$$` and `math` code blocks.
- Draws Mermaid diagrams when you read or edit a document: flowcharts, sequence, class and state diagrams, Gantt and pie charts
  and eleven more types.
- Changes a flowchart right on its picture: type the texts of its boxes and arrows, add boxes, and delete both.
- Light and dark themes that follow the system, with a choice of accent colour.
- English (US and UK), Spanish and French.

Planned: find and replace, spellcheck, and version history with device-to-device sync. See the
[roadmap](docs/plans/2026-12-19-development-roadmap.md).

## Platforms

| Platform | State |
| --- | --- |
| Windows 11 | The desktop app is built, tested and timed here. |
| Linux (Ubuntu 24.04 under WSL2) | The desktop app builds. Only its menus were tried by hand. |
| macOS | Builds and passes the tests in CI. Not yet used by hand. |
| Android | The viewer runs on a phone. It opens files read-only with the system's picker. |
| iOS | Not started. The shared UI code is checked for the target. |

## Getting started

There are no downloads yet, so you build from source.

You need [rustup](https://rustup.rs), which installs the toolchain named in `rust-toolchain.toml` on the first build.
On Windows you also need the MSVC build tools (the C++ workload). On Debian or Ubuntu, install:

```sh
sudo apt-get install -y mesa-vulkan-drivers libvulkan1 libxkbcommon-dev libwayland-dev mold pkg-config build-essential \
  libfontconfig1-dev libssl-dev libdbus-1-dev libasound2-dev libudev-dev libx11-dev libxcursor-dev libxrandr-dev \
  libxi-dev libxinerama-dev libgl1-mesa-dev
```

Then:

```sh
git clone https://github.com/iulianst/Nagira.git
cd Nagira
cargo run --release -p nagira-desktop -- path/to/file.md
```

Settings and the list of open files are kept in `%APPDATA%\Nagira` on Windows,
`~/Library/Application Support/Nagira` on macOS, and `$XDG_CONFIG_HOME/Nagira` (or `~/.config/Nagira`) on Linux.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check          # needs cargo-deny
```

The round-trip corpus in `tests/fixtures/roundtrip` must open and save back to its own bytes. The 20,000-line document
in `tests/fixtures/stress` is the performance fixture; timings and budgets are in [docs/performance.md](docs/performance.md).

```sh
cargo run --release -p nagira-ui --example measure --features measure
```

The Android app also needs the Android SDK and NDK (27.2.12479018), a JDK, `kotlinc` on the path, and the Rune
CLI:

```sh
cargo install --locked --git https://github.com/anomalyco/rune --rev 8a0a7bd74a68ae85f100450e9be3883fde8e5bce rune-cli
rune android build -p nagira-android --abi arm64-v8a
```

### Layout

| Path | What it is |
| --- | --- |
| `crates/core` | Byte-exact loading and saving, line endings, settings and the open-file list. |
| `crates/markdown` | Parses Markdown into a block tree keyed by source byte ranges. |
| `crates/render` | Turns the block tree into display items. |
| `crates/ui` | The viewer and editor, the file dialog and file watching. |
| `crates/i18n` | Interface translations. |
| `crates/platform` | What differs between operating systems. |
| `apps/` | The desktop app, the Android app and a placeholder for iOS. |
| `spikes/` | Throwaway experiments, not shipped. |
| `tests/fixtures` | Test documents. |
| `docs/` | Design, rules, specs, plans and known issues. |

## Documentation

- [Architecture](docs/architecture.md) and the [stack decision](docs/stack-decision.md)
- [Coding rules](docs/coding-rules.md)
- [Round-trip fidelity](docs/round-trip-fidelity.md)
- [Roadmap](docs/plans/2026-12-19-development-roadmap.md)
- [Performance](docs/performance.md) and [known issues](docs/known-issues.md)

## Contributing

Bug reports and pull requests are welcome. A file that Nagira changes when it should not is the most serious kind of
bug: please attach a small example. Before a pull request, read the [coding rules](docs/coding-rules.md), add a test,
and run the checks above.

## License

Nagira is released under the [MIT license](LICENSE).

The user interface is built on [Rune](https://github.com/anomalyco/rune) (MIT). A built app also contains the Inter and
IBM Plex Mono fonts (SIL Open Font License 1.1), cursor images from Chromium (BSD-3-Clause) and icons from
[Lucide](https://lucide.dev) (ISC, partly MIT, see [their license](crates/ui/src/icons/LICENSE)), which keep their own
licenses. Anyone distributing builds has to include those notices and the notices of the Rust dependencies.
