# bmac

An unofficial launcher for Minecraft: Bedrock Edition on Apple silicon Macs.

> **Not affiliated with Mojang or Microsoft.** Minecraft is a trademark of Mojang Synergies AB.
> bmac does not include the game. You need your own legitimately purchased copy, and the game
> files stay on your machine.

## Status

Early development. Nothing here runs the game yet. See [docs/STATUS.md](docs/STATUS.md) and
[docs/PLAN.md](docs/PLAN.md).

## How it works

- **Launcher** (this repo): a Tauri 2 app with a Rust backend and a React UI. It manages game
  versions and profiles and starts the engine as a separate process.
- **Engine** (separate repo, `bmac-core`): a fork of the open-source
  [mcpelauncher](https://github.com/minecraft-linux) core, which runs the Android build of the game
  natively. It is GPL-3.0 and kept apart from this repo.

## Development

Requirements: macOS on Apple silicon, Xcode command line tools, Homebrew, rustup, Node 24+, pnpm,
`just`, `sccache`, `cmake`, `ninja`.

```bash
just setup      # git hooks + pnpm install
just dev        # run the app with hot reload
just gate       # format, lint, types, unit tests
just gate-full  # adds builds and end-to-end tests
```

## License

No license has been chosen yet, so all rights are reserved for now. A license decision is pending
(ADR-005). The engine fork keeps its upstream GPL-3.0 license.
