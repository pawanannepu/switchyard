# 0029. Safe auto update

**Date**: 2026-12-12
**Status**: In Progress

## Summary

The app checks for updates (every six hours, and when you ask), verifies each update's signature with the public key built into the app before installing it, and keeps the previous version so a broken update rolls back on its own. It never restarts while agents run without asking you, and even then agents keep running: they live in the engine, which swaps over only when they finish (spec 0001's drain then swap). You can turn checks off. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: The app host uses Tauri's updater plugin with the minisign public key in `tauri.conf.json` and the GitHub release feed (`latest.json`, made by spec 0021's workflow); an update whose signature doesn't verify is refused by the plugin and never installed.
- **AC-2**: Host commands `update_check` (version, date and notes, or none), `update_install` (download, verify, install, with progress events), and `update_restart { force }`, which refuses with the running agent count unless `force`.
- **AC-3**: Rollback (**Assumed**: a copy of the previous bundle): before installing, the host copies the running app bundle to `<data dir>/update-backup/` and writes `update-pending.json`. When the updated app connects to its engine, the marker and backup are removed. If it starts twice without ever connecting, the third start restores the backup and relaunches it. A failed install that leaves no valid bundle restores the backup at once.
- **AC-4**: Global setting `updates.check` (default on). The UI checks on start and every six hours when on; Settings has the switch, Check now, and the status; an available update shows a banner with Install, then Restart, which explains that agents keep running and asks first when any do.
- **AC-5**: The public key is yours to generate once (`pnpm tauri signer generate`), with the private key only in the release workflow's secrets (spec 0021, AC-5).

## Build plan

1. Updater plugin, config, host `update.rs` with the three commands and rollback. (AC-1 to AC-3, AC-5)
2. Settings section, banner, restart confirmation. (AC-4)
