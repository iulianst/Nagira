# To do

Open suggestions not yet scheduled. Move an item into a spec or plan when work on it starts, and remove it here.

- **Use Rune's mobile docs and examples.** The Rune repo at the pinned commit has Android, iOS and architecture
  notes and examples. Base the `apps/android` and `apps/ios` shells on them.
- **Build mobile targets in CI early.** Android tools aren't installed on the dev PC yet, so CI must build Android
  from M1 to avoid skipping it. iOS builds on a macOS CI runner until a Mac is available.
- **Viewer render polish.** Quote bars and task-list checkboxes. The viewer ships indentation-only
  quotes for now (spec: basic Markdown viewer).
- **Virtualized scrolling and the large-document performance check** (roadmap M2): lay out and draw only
  visible blocks, then measure startup, RAM and scrolling with the 20k+ line stress document.
