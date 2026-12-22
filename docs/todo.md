# To do

Open suggestions not yet scheduled. Move an item into a spec or plan when work on it starts, and remove it here.

- **Use Rune's mobile docs and examples.** The Rune repo at the pinned commit has Android, iOS and architecture
  notes and examples. Base the `apps/android` and `apps/ios` shells on them.
- **Viewer render polish.** Quote bars. The viewer ships indentation-only
  quotes for now (spec: basic Markdown viewer).
- **Try the viewer on an iPhone without a Mac.** A small `apps/ios` that shows the viewer with the 20k-line
  document and its timings on screen; a CI job started by hand that packages an unsigned `.ipa` with Rune's
  `scripts/ios-app`; installed from Windows with a sideloading tool and an Apple ID. To check first: that the
  tool supports the phone's iOS version (27.2.1 on an iPhone 15 Pro, 2026-12-22).
