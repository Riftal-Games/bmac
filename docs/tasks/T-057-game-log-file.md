---
id: T-057
title: Capture each game's output in a log file that bmac follows line by line
milestone: M1
area: backend
status: in_progress
depends_on: [T-056]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/src/paths.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/launch.rs
---

## Goal
Each launch's client output lands in its own log file in the data folder. launcher-core follows that file and hands
each new line to a callback, which is the source of the app's live log.

## Acceptance
- [ ] The client's stdout and stderr are opened onto `<data dir>/logs/<profile id>/<UTC timestamp>.log`, not a
      pipe. A game outlives a bmac that exits without stopping it, and a closed reader cannot kill it with SIGPIPE.
      The newest 10 logs per profile are kept and older ones deleted. Tests.
- [ ] Lines from a stand-in child reach the callback in order. A partial line waits for its newline, and the last
      line without one is delivered at exit. Non-UTF-8 bytes do not stop the follow. Tests.
- [ ] `bmac launch <id>` prints `log: <path>` first, then the game's lines as they arrive. The file holds the same
      lines (crates/launcher-cli test with a stand-in client).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- One game at a time and finding a running game's log from another process (T-058), Tauri events (T-063), any
  parsing of the game's lines beyond splitting them.

## Context
- The client writes everything to stdout and stderr (core-build.md, "Start a game"). It no longer prints the sign-in
  result (patches.md, `17d59f7`). Logs stay in the data folder and are never uploaded.
- Follow by reading the file the child writes, for example polling every 100 ms until the child has exited and the
  file is read to its end. No new crate is needed for that.
- Put the logs folder name beside `VERSIONS_DIR` in paths.rs.

## Log
