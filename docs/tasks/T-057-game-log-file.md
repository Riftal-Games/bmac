---
id: T-057
title: Capture each game's output in a log file that bmac follows line by line
milestone: M1
area: backend
status: done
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

## Result
Merged a64af83 (2026-12-19), full gate PASS. The client's stdout and stderr go to one 0600 file
`<data dir>/logs/<id>/<UTC stamp>[_NN].log`; the newest 10 per profile are kept (never the new one; linked log
folders refused); `Game::wait_following` hands on lines in order (64 KiB cap). `bmac launch` prints `log: <path>`
then the lines. Live (builder, p2 on 1.26.71.1, before the review fixes): stdout and the log were byte-identical
(3110 lines). Untested: whether the game library writes sign-in material to its own output during a real sign-in.
