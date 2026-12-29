---
id: T-168
title: Take keyboard and mouse input from a local socket when a launch asks for it
milestone: M1
area: core
status: done
depends_on: []
e2e: false
paths:
  - core.lock
  - docs/upstream/client-cli.md
  - docs/upstream/patches.md
---

## Goal
A program on the same Mac, run by the same user, can press and hold keys, hold mouse buttons and turn the camera while
the game's window is behind other windows, so the Mac stays free for the person using it. Off unless a launch asks for
it with `--input-socket <path>`.

Today the game window turns mouse look off when it loses focus, and macOS sends held keys only to the window in front.

## The channel
- `mcpelauncher-client --input-socket <path>` creates a Unix stream socket at `<path>`. Without the option there is no
  socket, no thread and no change in behaviour. There is never a network listener, loopback included.
- The socket is owner-only (0600) from the moment it exists, whatever the umask. `<path>` must be absolute, short
  enough for `sun_path`, and in a folder that the user owns and nobody else can write to; it must not exist yet.
  Otherwise the client logs the reason and exits non-zero before the game starts. The peer's user id is checked on
  accept. The client removes the socket on every ordinary exit.
- One client at a time; a second connection is closed at once. When the connection ends, for any reason, everything it
  holds is released.
- One command per line, UTF-8, at most 1,024 bytes. Lines are answered in order with `ok ...` or `err <reason>`. A bad
  line changes nothing.
  - `key down <name>`, `key up <name>`: the names are listed in client-cli.md, and cover letters, digits, F1 to F12,
    arrows, Space, Enter, Escape, Tab, Backspace, Delete, Shift, Ctrl, Alt and the punctuation keys the game binds.
  - `button down <left|right|middle> [<x> <y>]`, `button up <left|right|middle> [<x> <y>]`
  - `move <x> <y>`: the pointer, in the window's pixels, for menus.
  - `turn <dx> <dy>`: mouse motion, for mouse look. Each value is within -200 to 200; a longer turn is several lines.
  - `scroll <dx> <dy>`
  - `text <characters to the end of the line>`: for a focused text field.
  - `state`: answers `ok size=<w>x<h> look=<0|1> text=<0|1> held=<names>`. `look` is 1 when the game has taken the
    pointer for mouse look, `text` is 1 when a text field has the focus.
- Every input goes through the same `WindowCallbacks` functions as the window system's own events, on the thread that
  polls the window. It never calls a game function and never sets a position or a rotation.
- Holding `key down w` keeps `w` held until `key up w`. A modifier that is held counts for the keys pressed with it.
- The client logs each input when it is delivered, and the hold time at each release. A `text` line is logged by its
  length only. An unknown or malformed line is never echoed to the log.

## Acceptance
- [x] Unit tests for the parser, the held-input bookkeeping and the socket's rules (mode, folder, second client,
      release on disconnect, an over-long line), run with the engine's own build or as a stand-alone test target.
- [x] A build without `--input-socket` opens no new file descriptor and starts no new thread.
- [x] Live, in the main session: with another app in front, a held `w` walks, `turn` turns the camera, a held left
      button breaks a block, and a menu button is pressed by `move` and `button`. `lsof` shows no network listener.
- [x] client-cli.md documents the option and every command; patches.md lists the commits.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- The launcher's own option (T-169), any UI, screenshots, touch and gamepad input, and any change to networking,
  sign-in, rendering or the game's code.

## Context
- mcpelauncher-client: `src/window_callbacks.cpp`, `src/fake_looper.cpp` (`pollAll`), `src/quit_signal.cpp`,
  `src/main.cpp`. game-window: `src/window_sdl3.cpp`, which needs no change.
- Asked for by Nasir on 2026-12-29. Nothing is pushed until Nasir has looked at it.

## Log

Build (Opus 5.6), review (Fable 5.2): round 1 FAIL (endless bytes without a newline, and connect-and-close floods,
could stall the game), fixed with a limit per poll, round 2 PASS. Checked live with TextEdit and then another app in
front, on test data: menus, a held `w`, camera turns, a block dug with the button held, chat, the inventory; a second
program is refused, a dropped connection lets every key go, and the socket is gone on exit. Then used on a riftal test
server: a held button broke a log (3.6 s) and two walks with camera turns. Client `bmac` b158fe1, bmac-core `ng`
9b29645, both fast-forwarded. Gate full PASS. Merged as 8a248a6.

Seen along the way, on 04160fe too, so not from this task: after a join that fails half-way, the next join from the same
game hangs at "Connecting to external server", and stopping the game then takes the 10 s kill. No task yet.
