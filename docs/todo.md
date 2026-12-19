# To do

Open suggestions not yet scheduled. Move an item into a spec or plan when work on it starts, and remove it here.

- **Pin the toolchain to Rune's.** The pinned Rune commit uses Rust 1.99.1 (its `rust-toolchain.toml`). Add our
  own `rust-toolchain.toml` with the same channel, plus `clippy` and `rustfmt`, to avoid compiler drift.
- **Use Rune's mobile docs and examples.** The Rune repo at the pinned commit has Android, iOS and architecture
  notes and examples. Base the `apps/android` and `apps/ios` shells on them.
- **Build mobile targets in CI early.** Android tools aren't installed on the dev PC yet, so CI must build Android
  from M1 to avoid skipping it. iOS builds on a macOS CI runner until a Mac is available.
- **Spike `rune-markdown` byte offsets.** Check exact byte ranges for nested blocks, CRLF and BOM input before
  building the block tree on them (roadmap M1, item 4).
- **Add workspace config at the start of M2.** Workspace `Cargo.toml` (pedantic clippy, release profile with
  `lto`, `codegen-units = 1`, `strip`), `.cargo/config.toml` with `+crt-static` for Windows, and `deny.toml`.
