---
id: T-105
title: Read a world's or a pack's icon with bmac content icon
milestone: M5
area: backend
status: in_progress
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
- [ ] `content::icon(data_dir, profile_id, kind, id) -> Result<Option<Icon>, ContentError>` with `Icon { format: Jpeg |
      Png, bytes }`; the format comes from the file's first bytes (`FF D8 FF` or the PNG signature), not its name, so a
      world icon that is really a PNG still shows. Tests.
- [ ] `None` for: no icon file, a file over 2 MiB (refused from its size before reading), a link, or bytes of any other
      type. Tests, including a solid-colour JPEG fixture made in the test.
- [ ] `id` must be one path component naming an existing folder of that kind: empty, `.`/`..`, a `/`, a leading `.`
      or NUL is `UnknownItem`, as is a missing one. Tests.
- [ ] `bmac content icon <profile id> <world|resource-pack|behavior-pack> <id> --out <file>` writes the bytes, or
      prints `no icon` and exits 0 (CLI tests).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Resizing or re-encoding. The magenta previews (T-100).

## Context
- The id check here is the one delete (T-113) uses too; put it in content/mod.rs.
- 2 MiB: a world icon is 800x450 JPEG (6,430 bytes on 1.26.71.1, T-100); pack icons are small PNGs. The cap keeps a
  hostile pack from making the app send megabytes through IPC.

## Log
552d652 Start T-105
Paths widened to src-tauri/src/ipc.rs and ipc/tests.rs: src-tauri's `From<ContentError> for ErrorKind` matches every variant, so a new `UnknownItem` does not compile without an arm. T-105 maps it to `disk` with a test; T-106 brings the `unknown_item` kind and replaces that arm.
