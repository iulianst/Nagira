# Nagira: version history and device sync

Dec 22, 2026 · @Iulian

Nagira will sync Markdown files directly between a desktop and a phone on the same Wi‑Fi, with one version history shared by both. There is no account and no server, and no file leaves the local network.

## Goals and limits

Some Nagira users refuse to keep their notes in a cloud. They should still be able to write on the desktop, read and edit on the phone, and go back to any earlier version from either one.

**The first release must:**

- Pair a phone and a desktop by scanning one QR code, with no account.
- Sync when Nagira is open on both devices and they share a Wi‑Fi network.
- Show the same version history on both devices.
- Preserve every byte of the user’s Markdown, including line endings, encoding and trailing spaces.
- Never overwrite an edit without saving it as a version first.

**It will not include:**

- Sync away from home, relay servers or any hosted service.
- Constant background sync on phones.
- Automatic merging of text, or live collaboration.
- More than two paired devices. The data model allows it, but it won’t be tested yet.

**It fails if** a user loses text, finds Markdown they didn’t write, or discovers that a file left their network.

## Approaches

Three decisions shape everything else: Nagira syncs devices itself, stores its own snapshots, and shares one history.

| Decision | Picked | Considered | Why |
| --- | --- | --- | --- |
| How devices sync | Direct sync built into Nagira | A folder synced by another tool such as Syncthing; the user’s own WebDAV or Git server | Best experience for users: one QR code and nothing else to install |
| How versions are stored | Our own snapshot store | Git underneath; a CRDT such as Automerge | Keeps exact bytes, stays out of users’ own Git repos, and never produces text nobody wrote |
| Who holds the history | One history shared by both devices | A separate history per device | The phone can restore yesterday’s desktop edit, and sync can tell when both sides changed |

The cost is that Nagira has to write and maintain the sync logic. That logic goes in its own Rust crate with no UI code, so it can be tested without a phone.

The connection uses [iroh](https://iroh.computer/blog/v1), a Rust library that connects devices by public key and can work without internet access. It carries bytes only, so the sync rules below are Nagira’s own.

## Version history

A version is a full copy of one file at one moment, and it never changes after it is saved. The user’s folder keeps only plain files; the history lives in Nagira’s app data.

### What a version holds

| Field | Purpose |
| --- | --- |
| Version ID | Random, except for automatic joins (see Sync) |
| File ID | Stays the same when the file is renamed or moved |
| Parent version IDs | One normally, two after a conflict is resolved, none for a new file |
| Path and state | Where the file was, and whether it was present or deleted |
| Content hash | BLAKE3 of the exact bytes; identical content is stored once |
| Device and time | Shown to the user; never used to decide which version is newer |

Version details go in SQLite. File contents are compressed with zstd and stored by hash. A 10 KB note with 100 versions takes about 1 MB before compression.

### When a version is saved

- After 30 seconds without typing, and at least every 5 minutes during continuous typing.
- When the file is closed or the app goes to the background.
- When another app has changed the file on disk.
- Before sync or a restore replaces anything.

Nothing is saved if the bytes match the latest version.

### Restore

Restoring adds a new version with the old content, so a restore can be undone and it syncs like any other edit.

### Cleanup

| Age | What is kept |
| --- | --- |
| Under 24 hours | Every version |
| Up to 7 days | One per hour |
| Up to 90 days | One per day |
| Older | One per week |

Cleanup removes a version’s content but keeps its small record, so both devices still know how versions relate. These contents are never cleaned up: the latest version, the last version both devices had, and either side of an open conflict.

The phone keeps 30 days of content by default. Older versions still appear in its list and are fetched from the desktop when the two are connected.

### Delete history for a file

This removes all earlier contents, hashes and paths, and keeps the current text. Only version IDs and their links remain. The request reaches the other device at the next sync, and the user sees it as pending until then.

## Pairing and connection

The user pairs once by QR code. After that, each device accepts connections only from the key it was paired with.

1. On the desktop, the user opens **Settings → Sync → Add phone** and a QR code appears.
2. The code holds the desktop’s public key, its local addresses and a one-time secret. It expires after 5 minutes.
3. The phone scans it, connects and proves it has the secret. A typed code is available if the camera can’t be used.
4. The desktop shows the phone’s name and asks the user to confirm.
5. The user picks which folders to share. Each one arrives on the phone as a new folder, so nothing already there is touched.

Private keys are kept in the operating system’s secure storage. **Remove device** on either side ends access at once, but files already copied stay where they are.

### Keeping traffic on the local network

**Do not use iroh’s standard `N0` preset.** It [turns on relay servers and an internet lookup service](https://docs.iroh.computer/connecting/local-address-lookup) alongside local discovery. Nagira must build its connection with both off, and an automated test must fail if any traffic goes to a public address.

Devices find each other again through local discovery (mDNS). If a router blocks it, Nagira tries the last known address, then offers to show a new QR code.

The status line is always visible: “Synced 2 min ago”, “Desktop not found on this Wi‑Fi” or “1 conflict”.

## Sync

The devices swap the versions each is missing, then settle every file by looking at parent links, not clocks.

*Diagram: The user is asked only when both sides really differ (sync flow for one file · 2 decisions)*

+ Save local edits
+ Swap new versions
+ Both changed?
+ Update older side
+ Same bytes?
+ Join silently
+ Keep both, ask
+ Save local edits → Swap new versions
+ Swap new versions → Both changed?
+ Both changed? → Update older side: no
+ Both changed? → Same bytes?: yes
+ Same bytes? → Join silently: yes
+ Same bytes? → Keep both, ask: no

```mermaid
flowchart LR
    A[Save local edits] --> B[Swap new versions]
    B --> C{Both changed?}
    C -- no --> D[Update older side]
    C -- yes --> E{Same bytes?}
    E -- yes --> F[Join silently]
    E -- no --> G[Keep both, ask]
```

If one device’s latest version descends from the other’s, only one side changed and the older side is updated. If neither descends from the other, both changed.

### Swapping versions

Each device numbers its own changes in order. A sync starts with “I have your changes up to 120”, and the other side sends the rest. An interrupted sync continues from there, and a version counts as received only once its content matches its hash.

### Writing files safely

1. Check that the file on disk still matches the version Nagira expects. If not, save it as a new version and decide again.
2. If the file is open with unsaved edits, save those as a version first.
3. Write to a temporary file, then swap it into place in one step where the system allows it.

### Conflicts

Each device keeps its own text on disk and the file is marked as in conflict. The user sees both versions side by side and picks one, or edits a combined text. The result becomes a new version with both as parents, which settles the conflict on both devices.

If both sides made the same change, Nagira joins them without asking. The joining version’s ID is derived from its parents, so both devices create the same one.

### Deletes, renames and name clashes

| Case | What happens |
| --- | --- |
| File deleted | Saved as a “deleted” version; removed on the other side and still restorable from history |
| Deleted on one side, edited on the other | The edit wins, the file comes back and the user is told |
| Renamed inside Nagira | Same file ID, so the history follows |
| Renamed by another app | Treated as a rename if a missing file and a new one have the same content; otherwise a delete and a new file |
| Edited on one side, renamed on the other | Both apply |
| Two new files with the same name | Both are kept, and one gets the device name added |
| Names that differ only in case, or that a device can’t store | The file isn’t synced, and the user is told why |

### Images

Images and other attachments in a shared folder sync too, up to 50 MB each. They follow the same rules, but only the latest version is kept.

## Phone limits

Phones restrict local discovery, background work and file access, so these points need native code outside the shared Rust crate.

- **iPhone discovery:** use Apple’s built-in Bonjour service. A Rust mDNS library sends multicast itself, which [needs an entitlement that Apple must approve](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.networking.multicast).
- **iPhone permission:** iOS asks before an app may use the local network. Explain why just before the prompt, and show how to turn it on if the user declines.
- **Android discovery:** use the system’s network service discovery (NSD).
- **Background:** sync runs when Nagira opens and while it is on screen. The app never promises more than that.
- **Files:** shared folders live in Nagira’s own storage on the phone, where files can be replaced safely. They should still be visible in the phone’s file manager.
- **Phone backups:** iCloud and Google backups could copy notes to a cloud. Exclude Nagira’s folders and history by default, with a setting to include them.

The history is stored unencrypted, like the `.md` files themselves, and relies on the device’s own disk encryption.

## Build order

History comes first because sync depends on it. Each stage is useful on its own and has one test that proves it.

| Stage | What gets built | Done when |
| --- | --- | --- |
| 0. Connection trial | Throwaway app: a desktop and a real iPhone and Android phone find each other and send a file | It works with the internet unplugged, and no traffic goes to a public address |
| 1. History on desktop | Snapshot store, history list, diff, restore, cleanup | Random edits, crashes and restores always return the exact original bytes |
| 2. One-way sync | Pairing, then desktop to phone, read-only on the phone | A sync cut off at any point finishes correctly next time |
| 3. History on the phone | Shared history list, 30-day limit, fetching older versions | Both devices list the same versions after a sync |
| 4. Editing on the phone | Two-way sync, conflicts, deletes, renames | Two simulated devices making random changes always end up identical, with no edit lost |

Stage 0 is the biggest risk, so it runs before any product code. Stage 2 suits the first read-only version of Nagira on phones.

## To confirm

These values are proposals and are cheap to change before stage 1:

- [ ] Save timing: 30 seconds idle, 5 minutes while typing
- [ ] Cleanup schedule, and 30 days of content on the phone
- [ ] Images sync without history, up to 50 MB each
- [ ] Phone backups exclude notes by default. A user who loses both devices then has no copy

The builder decides the crate layout, database tables, message format and diff library.

Stage 0 must answer two technical questions:

- [ ] Can iroh run with relays and internet lookup off, using addresses found by Bonjour and NSD?
- [ ] Can Rune apps on iOS and Android call the native code for discovery, camera and secure storage?
