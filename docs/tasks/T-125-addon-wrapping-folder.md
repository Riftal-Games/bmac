---
id: T-125
title: Import a .mcaddon zipped with one folder around its packs
milestone: M5
area: backend
status: done
depends_on: [T-112]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/tests/content.rs
---

## Goal
An add-on made by compressing its folder in Finder imports, as a pack made that way already does.

## Acceptance
- [x] When a `.mcaddon` has no item at its root and exactly one folder there, items are looked for in that folder, by
      T-112's rules and no deeper. `__MACOSX` and names starting with `.` do not count as that folder. Tests, one with
      an archive made by `ditto -c -k --keepParent`.
- [x] An import reads the manifests in a pack folder once, however many packs the add-on holds. T-111's and T-112's
      rules still hold: the read happens under the folder's lock, and a pack replaced by an earlier item of the same
      import is not looked up again. A test counts the reads.
- [x] A `.mcpack` inside a `.mcpack` inside an add-on stays packed. Test.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Telling the player about things in an add-on that bmac leaves out.

## Context
- From T-112's review. Importing 1,000 packs into a profile with 4,000 took 219 s in a debug build, nearly all of it
  re-reading manifests while the folder was locked.

## Log
Builder (ed0665e; Opus 5.6): the manifests in a pack folder are read once, after the locks and before the first rename, and each installed pack can be matched only once. 210 rounds with random kills always left each uuid a whole pack. 1,000 packs into a profile with 4,000 took 1.0 s (debug). Tested with `ditto`, not Finder's own Compress.
Review (Fable 5.2): PASS. In 270 random rounds the result was identical to main's, file for file, and a wrapped add-on gave the same as an unwrapped one. 80 kills and 40 rounds of imports and deletes at once lost no pack. Accepted: a second folder at the root, even an empty one, means no folder is looked into. Finder's own Compress is still untested; `ditto` with the options it is understood to use imports.
a403dc5 Merged. Full gate PASS.
