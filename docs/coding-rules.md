# Coding rules

These rules apply to all code in Nagira. When a rule conflicts with round-trip fidelity
([round-trip-fidelity.md](round-trip-fidelity.md)), fidelity wins.

## General

- **Simple first.** Write the most direct code that solves the problem. No speculative abstractions,
  generic layers or configuration "for later". Add them when a second real use appears.
- **Small, focused units.** A function does one thing. A module owns one concern. Split files that pass
  ~500 lines or mix unrelated concerns.
- **Clear names over comments.** Comments explain *why* (a constraint, a trade-off, a non-obvious
  invariant), not *what*. Every public item has a doc comment that states its contract.
- **No dead code.** No commented-out code, unused functions, or TODOs without an issue reference.
- **Follow existing patterns** in the codebase before inventing a new one.

## Rust

- **Formatting and lints are mandatory.** `cargo fmt` clean. `cargo clippy --all-targets -- -D warnings`
  clean, with `clippy::pedantic` enabled at the workspace level (allow individual lints only with a
  written reason).
- **No `unsafe`** outside dedicated platform-glue modules. Mark other crates `#![forbid(unsafe_code)]`.
  Every `unsafe` block has a `// SAFETY:` comment.
- **No panics in library code.** No `unwrap()`/`expect()` on fallible input (files, user data, parse
  results, platform APIs). Return `Result` and handle errors at the edge. `expect()` is allowed only for
  true invariants, with a message saying why it can't fail.
- **Errors:** typed errors (`thiserror`) in library crates, `anyhow` only in the app binary. Show the user
  a clear message; never crash or lose data on a bad file.
- **Types encode invariants.** Use newtypes for byte offsets, line numbers and block ids
  (`ByteOffset(u32)`, not bare `usize`), and enums instead of booleans or magic values.
- **Minimal visibility.** Default to private, then `pub(crate)`. `pub` only for a crate's real API.
- **Dependencies:** every new crate needs a reason (in the PR) and should be small, maintained and
  permissively licensed. Prefer what the UI framework already provides. Disable default features you
  don't use. Run `cargo deny` (licenses, advisories, duplicates) in CI.

## Code hygiene

- **Leave it cleaner.** Fix small problems you touch (a misleading name, a stale comment). Larger cleanups go
  in their own `refactor` commit, never mixed into a feature or fix.
- **No duplication.** Extract shared logic once the same code appears a third time, or immediately when
  copies must stay in sync. Don't extract things that only look alike.
- **No magic values.** Named constants for limits, sizes, timeouts and thresholds, defined once next to the
  code that owns them.
- **Consistent naming.** Rust conventions (`snake_case`, `CamelCase`, `SCREAMING_SNAKE_CASE`). One word per
  concept across the codebase (don't mix "doc", "document" and "file" for the same thing). No abbreviations
  except common ones (`id`, `len`, `ui`).
- **Short, flat functions.** Early returns over deep nesting. Keep nesting to about three levels and
  functions to about 50 lines; beyond that, split.
- **Minimal mutable state.** Prefer immutable values and pure functions. No global mutable state. Keep
  `RefCell`, `Mutex` and other shared mutability to well-defined places.
- **Explicit over clever.** No surprising macros, operator tricks or hidden side effects. A reader should
  understand a function without jumping through many files.
- **Tidy imports and modules.** No wildcard imports outside tests and preludes. `mod.rs`-free module layout
  (`foo.rs` + `foo/`). Imports grouped as std, external crates, then this workspace (rustfmt handles order).
- **Comments stay true.** A comment that no longer matches the code is a bug: update or delete it in the same
  change. TODOs reference an issue (`// TODO(#12): …`).
- **No debug leftovers.** No `dbg!`, `println!`/`eprintln!` debugging, temporary files or hard-coded paths in
  committed code. Use `tracing` for logging, with levels used consistently.
- **Warnings are errors.** No `#[allow(...)]` without a comment giving the reason. Build, clippy, doc and
  test output stay warning-free.
- **Clean working tree.** Generated files and build output are not committed (see `.gitignore`). Every
  commit builds and passes tests on its own.
- **Dependencies stay current and minimal.** Remove unused crates (`cargo machete` or `cargo udeps` in CI).
  Update dependencies on purpose, in their own `build` commit.

## Out-of-scope bugs and issues

A bug or problem found while working on something else is never silently ignored. Do one of two things:

- **Fix it in place** if the fix is small, low-risk and clearly correct. Put it in its own commit (usually
  `fix(...)`), with a test, separate from the task's own changes.
- **Report it to be fixed later** if the fix is large, risky, or needs a decision. Add an entry to
  [known-issues.md](known-issues.md): what's wrong, where (file and line or area), how to reproduce it,
  severity, and a suggested fix if known. Remove the entry when it's fixed.

Either way, mention it in the task report.

## Architecture

- **Keep the core independent of the UI.** Document model, parsing, edits, undo, file I/O and search live
  in plain Rust crates with no UI dependency, testable without a window. The UI crate only renders state
  and turns input into commands.
- **Isolate the UI framework.** Framework-specific code stays in the UI crate, behind Nagira's own thin
  view layer, so framework upgrades touch one place.
- **Isolate platform code.** OS specifics (file pickers, paths, permissions, mobile lifecycle) live behind
  one platform module with a small trait. No `cfg(target_os)` scattered through the codebase.
- **Byte ranges are the shared language.** Anything tied to document text (styles, hidden markers,
  widgets, search hits, diagnostics) is keyed by source byte range. Never keep a second copy of the text
  that can drift from the source.
- **One-way data flow.** Input → command → source edit → incremental re-parse → view update. No widget
  changes document state directly.

## Ready for themes and plugins

Color themes and plugins come later. Nothing is built for them now: no plugin interface, no registry, no trait with
one implementation. New code only keeps the way open, where that costs next to nothing:

- **Colors have one home.** A view takes its colors from the theme or from `crates/ui/src/style.rs`, never from a
  literal of its own. The same goes for a font or a size that several views share.
- **The model says what, the view says how.** `nagira-markdown` and `nagira-render` name what a part is, such as a
  heading or a keyword, and hold no colors, fonts or widgets.
- **Each action is a command.** What a button, a menu item or a shortcut does has one definition with a fixed id, and
  all of them go through it.
- **Text changes by edits only.** A feature returns the byte ranges to replace. One place checks them, applies them
  and keeps the undo step. No feature writes to the document or the file by itself.
- **A kind of block has its own module.** What draws or edits it, as for diagrams, formulas and code, stays behind a
  small interface. The page does not know its insides.
- **Slow work can be given up.** Work on content whose time has no known limit runs on a worker with a time limit and
  a size limit, and a failure shows the source or a message.
- **Stored files can grow.** A reader of settings skips keys and values that it does not know.

Old code that breaks one of these is changed when a task touches it anyway, not for its own sake.

## Performance and resource use

- **Never block the UI thread.** File I/O, parsing of large inputs, image decoding, diagram/math
  rendering and search run in the background. The UI thread only applies results.
- **Do only the work that's visible or changed.** Re-parse only edited blocks. Lay out and paint only
  visible blocks. Highlight and render lazily. No timers or animation loops while idle: a still window
  uses ~0% CPU.
- **Allocate deliberately.** No allocations in per-frame or per-keystroke hot paths when avoidable. Reuse
  buffers, borrow (`&str`, `Cow`) instead of cloning, pre-size collections. Prefer compact data (`u32`
  offsets, `SmallVec`, interned strings) for per-block and per-span data.
- **Bound every cache.** Caches (layouts, highlights, decoded images, rendered diagrams) have a size limit
  and eviction policy, and are dropped for documents that are closed. Decode images at display size, not
  full resolution.
- **Respect mobile limits.** Assume low RAM, thermal throttling and app suspension. Release caches when the
  app goes to the background or the OS signals memory pressure. Save state before suspension.
- **Measure, don't guess.** Performance changes come with numbers. Keep benchmarks (`criterion`) for
  parsing, incremental edits and layout, and track startup time, RAM and frame time against the 20k+ line
  stress document. A regression beyond the agreed budget blocks merging.
- **Keep the binary lean.** Watch binary size per release. Optional heavy features (diagrams, math) load
  lazily or sit behind cargo features.

## Testing

- **Every change comes with tests.** Bug fixes start with a test that reproduces the bug.
- **Unit tests** next to the code. **Integration tests** for the core crates. **Property tests**
  (`proptest`) for parsing, edits and undo. **Headless UI tests** for rendering and input.
  CI gives the property tests the same documents in every run (`PROPTEST_RNG_SEED`), so that only a change makes them
  fail there. Runs on a computer of a developer search with new ones.
- **Round-trip tests** are required for anything that touches the document (see [round-trip-fidelity.md](round-trip-fidelity.md)).
- **Scenarios.** Each feature that a user sees comes with its scenarios in `tests/fixtures/scenarios/`, in the same
  change, and so does each fixed bug that clicks and keys can show. They run after every task, also when only another
  crate changed: `cargo nextest run -p nagira-desktop`. An expected file or an `allow` changes only on purpose, and
  the commit says why. What a scenario has and what is checked: [the spec](specs/2026-12-30-scenario-tests.md).
- **Pictures of the scenarios** are compared on the one PC that has the approved ones, before a merge that changes what
  is seen: `cargo test -p nagira-desktop --test scenarios pictures -- --ignored`, with `NAGIRA_PICTURES` set to their
  folder. For one that changed or is new, look at its `.new.png`. It takes the place of the approved one by hand, and
  only on purpose.
- **Tests are fast and deterministic.** No sleeps, no network, no dependency on the machine's locale,
  fonts or time zone. One exception: a scenario waits until the app is done, but for no fixed time.
- CI runs fmt, clippy, tests and builds for all five targets on every change.

## Documentation

- **All documentation lives in `docs/`.** No docs in other folders: not in the repo root, in crate folders,
  or in tool-specific folders.
- **Specs go in `docs/specs/`.** What a feature must do and why: behavior, constraints, acceptance criteria.
- **Plans go in `docs/plans/`.** How a piece of work will be done: steps, order, files touched, tests.
- **Naming:** lowercase, words separated by hyphens. Specs and plans start with the date:
  `YYYY-MM-DD-<topic>.md` (e.g. `docs/plans/2026-12-20-markdown-viewer.md`).
- **Everything in `docs/` is tracked** and committed together with the work it describes.
- **Keep docs current.** A change that makes a doc wrong updates that doc in the same commit. Delete docs
  that no longer apply instead of leaving them stale.
- Code-level documentation stays in the code as doc comments; `docs/` is for everything else.

## Commits and reviews

- Small, focused commits and PRs. One logical change each.
- **Commit messages follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/):**
  `<type>(<optional scope>): <description>`, then an optional body (the *why*, if it isn't obvious) and
  optional footers.
  - Types: `feat` (new feature), `fix` (bug fix), `perf`, `refactor`, `test`, `docs`, `build`, `ci`,
    `style` (formatting only), `chore`, `revert`.
  - Scope: the crate or area touched, lowercase (e.g. `fix(parser): …`, `feat(viewer): …`,
    `docs(specs): …`).
  - Description: imperative, lowercase start, no trailing period. Whole header ≤ 72 characters.
  - Breaking changes: `!` after the type/scope (`feat(core)!: …`) and a `BREAKING CHANGE:` footer
    explaining it.
  - Footers reference issues (`Refs: #12`, `Closes: #12`). Never AI attribution trailers.
- Don't mix refactoring with behavior changes in the same commit.
- **No AI attribution.** Commit messages, trailers, branch names, PRs, reviews, code comments and docs never
  mention AI tools, assistants or models.
- **No AI-specific files in the repo.** Agent and assistant configuration files stay local and are listed in
  `.gitignore`.
- **Review every change before it's done.** Each task ends with a review of its full diff against these
  rules and [round-trip-fidelity.md](round-trip-fidelity.md), and the findings are fixed before merging.
