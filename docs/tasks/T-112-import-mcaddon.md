---
id: T-112
title: Import every pack and world inside a .mcaddon
milestone: M5
area: backend
status: done
depends_on: [T-111]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/tests/content.rs
  - crates/launcher-cli/src/main.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/tests.rs
---

## Goal
`bmac content import` takes a `.mcaddon`, adding each pack and world inside it as T-110 and T-111 do, all of them or
none.

## Acceptance
- [x] Inside a `.mcaddon`, each top-level `.mcpack` or `.mcworld` entry and each top-level folder holding a
      `manifest.json` is one item; a `manifest.json` at the root makes the whole file one pack. Nested archives are
      read one level deep only. Tests.
- [x] A nested archive is copied into the import's temp folder, capped by the same per-file limit, then unpacked with
      the remaining total limit; the totals count across all items. Test with an inner archive over the cap.
- [x] Every item is unpacked and checked before any is renamed into place; an `Unsupported` or `NotContent` item fails
      the whole import and leaves the game folders unchanged. Tests.
- [x] CLI test: a fixture `.mcaddon` with one behaviour pack and one resource pack prints two lines and both are
      listed by `bmac content packs`.
- [x] An archive with more entries than the limit is refused before its entry list is read into memory, whatever count
      its end record states. Tests, with a nested archive.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- `.mctemplate`, skin packs.

## Context
- A failure between two renames (disk full, say) can leave the earlier items in place; record that in the module
  docs. Everything before the first rename is all-or-nothing.

## Log
From T-111: `pack::check` reads and validates a pack without changing anything, and `add` does the moves, so every item can be checked first. Imports take turns through a lock on the pack folder.
main.rs is for help text only; ipc.rs and its tests only if a new `ContentError` variant needs a `disk` arm (T-114 replaces those).
The entry limit before parsing was added during the build: a small `.mcaddon` could expand to an inner archive with some 20 million entries, all held in memory before the check.
Builder (b17c2aa; Opus 5.6): every item is unpacked, checked and its target locked before the first move; an error between moves puts everything back. Two packs of one kind with one uuid are refused (`RepeatedPack`). A new check walks the zip's directory without storing it and refuses a wrong count, a directory over 32 MiB or too many entries before the zip library parses: 417 MB down to 11.5 MB for an inner archive of 2 million entries. 400 kill runs always left whole packs. Left out of an add-on without a word: a world as a plain folder, a nested `.mcaddon`, and packs one folder deeper.
Review (Fable 5.2): PASS. 170 kill runs and 12 rounds of five imports at once never lost a pack; 4.2 million mutated archives never got the check and the zip library to read different directories; hostile files peak near 11 MB. Follow-up T-125: an add-on zipped with one folder around it is refused, and every pack in it re-reads all the profile's manifests. Not tried: archives from 7-Zip, WinRAR and Windows Explorer.
A release build ignores `BMAC_DATA_DIR`, and the reviewer's timing runs with one imported test packs into the real data folder. They were moved out again and nothing else changed. A release build must be given a `HOME` in a temp folder for tests.
56761e3 Merged. Full gate PASS on top of T-113.
