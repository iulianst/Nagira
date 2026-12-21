# Plan: round-trip corpus

Spec: [docs/specs/2026-12-21-round-trip-corpus.md](../specs/2026-12-21-round-trip-corpus.md). Rules:
[docs/round-trip-fidelity.md](../round-trip-fidelity.md). Each step ends green: fmt, clippy, tests.

## 1. Spec and plan (this step)

- Spec and this plan, committed alone.

## 2. Corpus files

- Write the files in `tests/fixtures/roundtrip/` with exact bytes. Line endings, the BOM and the missing final
  newline are the point of the cases, so the files are written as bytes from a throwaway script, not through an
  editor. The script is not committed.
- Replace the placeholder `.gitkeep` in that folder.
- Check by reading the bytes back: each case has the bytes it names (CRLF count, BOM, final newline).

## 3. Round-trip test in `nagira-core`

- `crates/core/tests/roundtrip.rs`: walk `tests/fixtures/roundtrip` and `tests/fixtures/stress` (recursively,
  sorted); for each file, `Source::load`, then `save::write` to a scratch copy with the same BOM and text, and
  compare bytes.
- Assert the walk found at least the number of files the corpus holds, and the stress document.
- Test: a file that is not UTF-8 fails to load and is not touched on disk.
- Check: fmt, clippy, tests.

## 4. Render test in `nagira-render`

- `crates/render/tests/corpus.rs`: the same walk; each file is parsed and built into display items. The test
  passes when nothing panics. If a file panics, fix the parser or the item builder in its own commit, add the case
  to the regression tests of the crate that owns the bug, and keep the file.
- Check: fmt, clippy, tests.

## 5. Review and roadmap

- Review the diff: the corpus is complete for the spec's categories, no file is an AGENTS.md or CLAUDE.md copy,
  line endings are as the cases name them, no AI attribution.
- Update the roadmap: M2 item 7 is done except the parts that need editing (M3).
- Commit each step with Conventional Commits messages. Never push.
