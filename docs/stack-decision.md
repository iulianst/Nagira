# Stack: Nagira Markdown viewer/editor

Choice: **Rust + Rune** (GPU-rendered native UI), with the Markdown source as the only source of truth.

Targets: Windows, Linux, macOS, Android and iOS, from one codebase.

## The core problem

A full-featured Markdown editor is mostly a rich-text problem:

- rendered formatting while typing (WYSIWYG-style);
- rendered tables, images and links;
- code blocks with language highlighting;
- math and Mermaid diagrams;
- find/replace, spellcheck, IME input (e.g. Asian languages) and accessibility;
- smooth editing of very large documents.

On top of that, Nagira must never rewrite the user's Markdown. Opening and saving an unchanged file gives the
same bytes, and an edit changes only the bytes it has to. Rules and tests are in
[round-trip-fidelity.md](round-trip-fidelity.md).

## Components

| Layer | Choice | Notes |
|---|---|---|
| Language | **Rust** | Single native binary per platform, no webview, no JS runtime |
| UI framework | **Rune** (`github.com/anomalyco/rune`, MIT) | GPU-rendered (Metal / DX12 / Vulkan, WebGPU on the web). Runs on macOS, Windows, Linux, iOS and Android. Own text, layout and animation stack. Runs headless, for automated UI tests. Pin to a specific git commit (`8a0a7bd74a68ae85f100450e9be3883fde8e5bce` is used in production by OpenCode's desktop app, a known-good reference) |
| Text editing | **`rune-edit`** | Caret, selection, multi-caret, undo history, IME, paste. Used as the engine over the **raw Markdown text**, not its rich-text formatting model |
| Markdown parsing | **`rune-markdown`** | CommonMark + GFM, no dependencies, `pulldown-cmark`-style events with exact byte offsets. Re-parse incrementally by block |
| Large documents | Rune's `virtual-list` and `partial-damage` features | Lay out and redraw only visible blocks |
| Code highlighting | **`rune-highlights`**, pinned to the same commit as Rune | Reads only the blocks that are built, up to 16 KB of each, and keeps their colors as long as they are built. It adds 1.03 MB to the Windows release binary, which has 52.8 MB with it. It stops itself with a panic on some code and catches it, so no build profile may set `panic = "abort"` |
| Diagrams | **`rune-mermaid`** (MIT), pinned to the same commit as Rune | Render lazily, only when on screen. Nagira reads the SVG that it writes back into shapes and labels, since its own drawing cannot leave the thread it was made on. Nothing promises that this SVG stays the same, and a form that the reader does not know leaves the diagram as code. So the test `every_type_is_drawn` has to pass when Rune is upgraded. It adds 1.4 MB to the Windows release binary, which has 47.3 MB with it |
| Math | **RaTeX** `ratex-parser` and `ratex-layout` 0.1.16 (MIT), pinned exactly. Parses KaTeX-style LaTeX and lays it out; `ratex-types` 0.1.16 (MIT) has the types of the result, and `ratex-font` 0.1.16 (MIT) says which letter of a font stands for a mathematical letter of Unicode. Nagira writes it as an SVG with the outlines of the letters, which `rune-font` (MIT, pinned to the same commit as Rune) reads from the fonts in `ratex-katex-fonts` 0.1.16 (0.51 MB; the crate is MIT, the fonts are OFL-1.1), and Rune draws that. Letters that these lack come from the fonts of the system, through functions that Rune does not document (`script_fallback_paths`, `load_blob`), so check them when Rune is upgraded. Behind the `math` cargo feature, with `mhchem` (`\ce`, `\pu`) behind its own feature because it adds about 2.4 MB. Both apps have both features on by default. With both, the Windows release binary has 51.7 MB, 4.4 MB more than without. Chosen in [spike 3](spikes/2026-12-21-math-rendering.md) |
| Spellcheck | `rune-spell` / Hunspell (Rune's `hunspell` feature) | |
| Kinds of characters | **`rune-unicode`** (MIT), pinned to the same commit as Rune, in `nagira-core` | Tells letters, combining marks, decimal digits and what is not seen, for the names of sites and headings and for plain addresses. The standard library does not. `rune-highlights` brings it already |
| Accessibility | `rune-a11y` | |
| Menus on Linux | **`rune-kit`** with only its `menu` feature (MIT), pinned to the same commit as Rune | Rune has native pop-up menus on Windows and macOS, not on Linux. There the window draws them through `App::on_popup_menu`, with the kit's keys, focus, placement and screen reader roles. A dependency on Linux only, and of the tests: it adds 470 KiB (1.2 %) to the Linux release binary of 38.3 MiB and nothing on Windows, where it would add 715 KiB |
| Text in SVG images | Rune's `svg-text` feature, with the fonts of the system | Rune leaves the text out otherwise. The files of a font come from a function that Rune does not document (`installed_family_files`), so check it when Rune is upgraded |
| File dialog | Rune's `native-file-dialog` feature (`Tx::open_file`) | Desktop OS dialog; the answer arrives on a later frame. Mobile document pickers come later |
| File watching | `notify` 9 | Watches the shown file's folder through the native backends on all five targets (inotify, ReadDirectoryChangesW, FSEvents, kqueue). Rune's `rune-fs-watch` was not used: it polls on macOS and mobile, which would cost CPU while idle. Reload when the file changes on disk; never silently overwrite external changes |
| Line diff | `similar` 3 (Apache-2.0), in `nagira-core` | Tells which lines a replaced text kept, so they keep their line endings and new ones take the file's style |
| Saving | `xattr` 1 on Linux, Android and macOS, `windows-sys` 0.61 on Windows (both MIT OR Apache-2.0), in `nagira-platform` only | A new file that replaces an old one gets its extended attributes; on Windows `ReplaceFileW` keeps access rules, streams and creation time, and the Restart Manager names the programs that have a file open |
| Device check | `libc` 0.2 (MIT OR Apache-2.0) on Android only, in `nagira-platform` | Reads the chip's name, to keep off the GPU where its driver crashes |
| Downloads | `ureq` 3 and `rustls` 0.23 with `aws-lc-rs` (all MIT, Apache-2.0 or ISC), on the desktop only, in `nagira-platform` | Images from the web. A small blocking client for threads of our own. Certificates are checked with the system's own list |
| Workspace search | `ignore` + `grep` crates | |
| Localization | **Fluent** (`fluent-bundle` 0.16, Apache-2.0 OR MIT), catalogs compiled into the binary in `crates/i18n/locales/`. The system language is read with `sys-locale` 0.3 (Android, iOS, macOS, Linux, Windows; MIT OR Apache-2.0). English is the source catalog and the fallback. Rune's own menu words follow the same language through `rune::set_labels` |
| Icons | **Lucide** 1.96.0 (ISC, partly MIT) | The shapes of the icons in use are copied into `crates/ui/src/icons.rs`, with the license beside it. No dependency |
| Allocator | `mimalloc` | |

## Why Rune

- **Speed and memory.** Native GPU rendering: no webview processes, no JS, no IPC serialization. For
  reference, OpenCode's Rune desktop app starts almost instantly and uses about 124 MB RAM.
- **Rich text is already there.** `rune-edit` provides a full text-editing engine. `rune-markdown` reports
  exact byte offsets into the source, which is what a source-preserving editor needs.
- **The rest of the feature set is largely covered**: highlighting, Mermaid, Hunspell spellcheck,
  accessibility, virtualized lists, partial redraw.
- **One codebase for desktop and mobile**, with the same renderer and the same behavior everywhere.
- **Testability.** Headless rendering lets the UI be tested automatically in CI.

## Editing model: live preview over source

| | Rich-text document model | Live preview over source (chosen) |
|---|---|---|
| Buffer holds | Formatted text (marks, blocks) | The raw Markdown bytes |
| Saving | Serialize the model to Markdown | Write the buffer |
| Round-trip fidelity | Lossy: `*` vs `_`, wrapping, spacing, table padding and unknown syntax get normalized or lost | Exact by construction |

The view hides syntax markers (`**`, `#`, `` ` ``, `[]()`), also at the caret, so it works as a rich text editor
over the raw bytes. Source Edit shows them. Tables, images, math and diagrams are rendered as widgets
whose actions turn into minimal source edits. `rune-edit`'s own rich-text model and its HTML import/export are
**not** used for saving.

The viewer uses the same pipeline (parse events with byte offsets, rendering keyed by byte range), so it
becomes the base of the editor.

## Alternatives considered

| Option | Why not |
|---|---|
| **GPUI + GPUI Kit (Zed's UI library)** | Very fast and proven for code editing, but no Android/iOS, and no Markdown live-preview pieces. **Fallback** if Rune proves too unstable on desktop |
| **Tauri / Electron + a web editor** | Webview processes cost much more RAM and startup time. Inconsistent webviews (WebKitGTK on Linux) |
| **Slint / egui / iced** | Text widgets are plain text or limited; the editor and renderer would be written from scratch |
| **Qt** | Basic Markdown only; math and diagrams are hard. Not Rust-native |

## Risks and how to handle them

- **Rune is young** (crates at 0.0.1, API churn, docs mostly in source code and examples). Pin a git commit,
  upgrade on purpose, and keep Rune-specific code behind Nagira's own thin view layer.
- **Mobile support is the least proven part.** Build and run the viewer on Android and iOS from the first
  version, not at the end. Check file access through the system document pickers, touch scrolling, text
  selection, and the on-screen keyboard and IME.
- **The live-preview view may not fit `rune-edit` as-is** (hidden ranges, per-range styles, embedded widgets).
  An early spike decides this. Fallback: Nagira's own editor view on top of Rune's text layout, with
  `rune-edit` used only for caret, selection, IME and undo, or not at all.
- **Math rendering** is decided ([spike 3](spikes/2026-12-21-math-rendering.md)): RaTeX. RaTeX has no
  deadline or input cap, so Nagira runs layout on a worker thread with its own limits. The `\tag` placement
  defect is logged in [known-issues.md](known-issues.md).
- **Nested structures** (a code block inside a list item inside a quote) don't map onto a flat line/block
  model. The view must handle them from parse events instead of a simplified block list.

## Performance guidelines for the build

- Parse incrementally: re-parse only the blocks an edit touches.
- Lay out and paint only visible blocks (`virtual-list`, `partial-damage`). Never redraw while idle.
- Render Mermaid, math and images lazily and off the UI thread. Cache the results per block.
- Do file reads, watching and workspace search off the UI thread.
- Release profile: `lto`, `codegen-units = 1`, `strip`, `mimalloc`. Static CRT on Windows.
- Keep a 20k+ line stress document in the repo. Check startup, RAM, typing latency and scrolling on every
  platform, including a mid-range phone.
