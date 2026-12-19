---
id: T-058
title: Allow one running game at a time across every bmac process
milestone: M1
area: backend
status: done
depends_on: [T-057]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/Cargo.toml
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/launch.rs
  - Cargo.toml
  - Cargo.lock
---

## Goal
While a game runs, every bmac process (the CLI or the app) knows which profile is playing. A second launch is
refused, and any bmac process can stop the running game.

## Acceptance
- [ ] A launch writes `<data dir>/game-running.json` with the pid, the profile id and the log path, and removes it
      when the game exits. `launch::running(data_dir)` returns that record while the game lives. A record whose pid
      is gone, or whose pid is not running the helper bundle's executable, counts as stale and is removed. Tests,
      including a reused pid.
- [ ] A launch while a live record exists is refused with an error that names the running profile. Tests.
- [ ] `bmac stop` stops a game started by another bmac process, through T-056's stop path. With no game running it
      prints `no game is running` and exits 0. The `bmac launch` that started the game then exits as `stopped`. A
      crates/launcher-cli test checks this with stand-in clients.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Streaming the log of a game started by another process into the app (later). Tauri and UI.

## Context
- One at a time: every client run shares `XDG_DATA_HOME`, and so the `file_handler` socket (client-cli.md, "The data
  folder").
- Write the record like profiles.rs does (temp file, then rename) and check the same symbolic-link cases.
- Checking a pid's executable needs no unsafe code. A safe crate such as `libproc`, or `ps -p <pid> -o comm=`, are
  both fine. Name any new crate and its licence in your report.

## Log

## Result
Merged 470ec2b (2026-12-19), full gate PASS. `<data dir>/game-running.json` (0600, atomic, under an flock) records
pid, start time, profile, log and owner; a record is live only while `ps` shows the same start time and argv[0];
stale records are removed and never signalled. A second launch is refused naming the profile; `bmac stop` asks the
owner to stop the game, or stops it itself if the owner is gone. Live (builder, p2 on 1.26.71.1): second launch
refused, `bmac stop` stopped the game, record removed. Notes for later: T-061's stand-in must satisfy the argv[0]
check; T-063 should hold a `Playing` and wait on it in a thread.
