---
id: T-105
title: Read a world's or a pack's icon with bmac content icon
milestone: M5
area: backend
status: done
depends_on: [T-104]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/content.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/tests.rs
---

## Goal
launcher-core returns the bytes and image type of a world's `world_icon.jpeg` or a pack's `pack_icon.png`, capped in
size, for the app to show.

## Acceptance
- [x] `content::icon(data_dir, profile_id, kind, id) -> Result<Option<Icon>, ContentError>` with `Icon { format: Jpeg |
      Png, bytes }`; the format comes from the file's first bytes (`FF D8 FF` or the PNG signature), not its name, so a
      world icon that is really a PNG still shows. Tests.
- [x] `None` for: no icon file, a file over 2 MiB (refused from its size before reading), a link, or bytes of any other
      type. Tests, including a solid-colour JPEG fixture made in the test.
- [x] `id` must be one path component naming an existing folder of that kind: empty, `.`/`..`, a `/`, a leading `.`
      or NUL is `UnknownItem`, as is a missing one. Tests.
- [x] `bmac content icon <profile id> <world|resource-pack|behavior-pack> <id> --out <file>` writes the bytes, or
      prints `no icon` and exits 0 (CLI tests).
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Resizing or re-encoding. The magenta previews (T-100).

## Context
- The id check here is the one delete (T-113) uses too; put it in content/mod.rs.
- 2 MiB: a world icon is 800x450 JPEG (6,430 bytes on 1.26.71.1, T-100); pack icons are small PNGs. The cap keeps a
  hostile pack from making the app send megabytes through IPC.

## Log
552d652 Start T-105
Paths widened to src-tauri/src/ipc.rs and ipc/tests.rs: src-tauri's `From<ContentError> for ErrorKind` matches every variant, so a new `UnknownItem` does not compile without an arm. T-105 maps it to `disk` with a test; T-106 brings the `unknown_item` kind and replaces that arm.
Builder (18d4a40): `content::icon` sniffs JPEG or PNG from the first bytes, refuses over 2 MiB from metadata before reading (plus a one-byte-past-the-cap read), and returns None for a link, FIFO or other bytes; `item_folder` is the id check (empty, leading `.`, `/`, any control character, missing, file or link is `UnknownItem`) for T-113 to reuse; `bmac content icon ... --out` prints `jpeg`/`png` or `no icon`. Hand-built solid JPEG fixture, no new dependency. launcher-core content:: 57 passed, launcher-cli content 15 passed, fast gate PASS.
Review: PASS. Nits left: the 2 MiB test passes if either size guard is removed alone; an id past the name length limit is `Read`, not `UnknownItem`; `--out` is written in place, not atomically. Folder-swap gap between `item_folder` and the open noted in T-113.
f9bef83 Merged. Full gate PASS (wdio 2+19+8+15, 4 spec files).
