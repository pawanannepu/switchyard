# 0030. Linux and Windows support

**Date**: 2026-12-12
**Status**: In Progress

## Summary

switchyard keeps one engine and one UI on every platform, with operating system code only in `sy-infra`, `sy-client` and the app host (spec 0001). Linux is supported in this pass: the same engine over a Unix socket, agents in PTYs, notifications, the Secret Service keyring, a bubblewrap sandbox, editor and terminal handoff, `.deb` and AppImage packages, and CI on Linux. Windows is designed here and started: the parts that are already portable build on Windows in CI, and the Windows specific engine pieces are listed with their design so the next pass can build them one by one. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1 (Linux sandbox)**: When `bwrap` (bubblewrap) is installed and can create a sandbox (checked once with `bwrap --ro-bind / / true`), agent runs start under `bwrap --die-with-parent --ro-bind / / --dev-bind /dev /dev --proc /proc --bind <each writable dir> …` with the same policy as macOS (spec 0010). Without it, runs start unconfined and the chip says so.
- **AC-2 (Linux handoff)**: Editors found on `PATH` (`code`, `cursor`, `zed`, `windsurf`, `subl`, the JetBrains launchers) open with `<cmd> <dir>`; terminals (`gnome-terminal`, `konsole`, `xfce4-terminal`, `kitty`, `alacritty`, `wezterm`, `foot`, `ghostty`, `xterm`) open in the worktree with their own working directory flag.
- **AC-3 (packages)**: `tauri.linux.conf.json` builds `deb` (depending on `git`, recommending `bubblewrap` and `gnome-keyring`) and `appimage`; `tauri.windows.conf.json` builds `msi` and `nsis`. Release builds add a Linux job that uploads the `.deb` and `.AppImage` to the draft release.
- **AC-4 (CI)**: CI runs the full Rust and UI checks on Ubuntu as well as macOS, and `cargo check` of the portable crates (`sy-protocol`, `sy-adapter-api`, the adapters, `sy-core`) on Windows.
- **AC-5 (Windows design, next pass)** (**Assumed** order): 1. a named pipe transport in `sy-client` (`\\.\pipe\switchyard-<user SID>`, a DACL for the current user only) behind the same `Listener` and `Stream` types; 2. a single instance lock with `LockFileEx`; 3. agents in ConPTY with a Job Object per run in place of process groups (stop, sweep, limits); 4. the login environment from the user's environment block; 5. `sy-signal` and `sy-mcp` over the pipe; 6. editor and terminal handoff with `cmd /c start`-free `CreateProcess` argument arrays; 7. sandboxing through an AppContainer or a restricted token. Until then the Windows app is not shipped.

## Build plan

1. Linux sandbox and handoff in `sy-infra`. (AC-1, AC-2)
2. Platform bundle configs; the Linux release job. (AC-3)
3. CI matrix. (AC-4)
4. Windows, in the order of AC-5, next pass.

## Consequences

**Positive**: Linux users get the full product; Windows has a concrete path.
**Negative**: Windows isn't shippable yet; the scope keeps feature 35 in progress until it is.
