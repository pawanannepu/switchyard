# Platform

Releases, documentation, updates and reach. Back to the [index](index.md).

## Slice 6: Recovery and first release

### 24. Signed macOS release · in-progress
A signed, notarized macOS download for early users, built by a repeatable release pipeline.
**Done when:** one release command or CI run produces a signed and notarized macOS build; it installs and opens with no security warnings; each release has a version and notes.
**For now** (decided 2026-12-13): releases go out ad hoc signed, without an Apple Developer account, so macOS warns on the first launch (spec 0021, AC-6). Signing and notarization start once the Apple secrets exist.
spec [0021](../specs/0021-signed-macos-release.md) · code in `.github/workflows/release.yml`, `scripts/release.mjs`, `scripts/build-engine.mjs`, `scripts/release-check.mjs`, `scripts/updater-manifest.mjs`, `CHANGELOG.md`, `apps/desktop/src-tauri/tauri.conf.json`
- [x] Design it (spec): `/architect signed macos release`
- [x] Build it: `/develop signed macos release`
  - [x] Version script and changelog gate (AC-1)
  - [x] Release workflow: universal build, signing, notarization (AC-2, AC-5)
  - [x] Release check, staple, draft release with updater artifacts (AC-3, AC-4)
  - [x] Ad hoc signed releases, the updater feed for every platform, a trial run that publishes nothing (AC-6 to AC-8)
- [ ] Verify it: `/check verify signed macos release` (skipped in the one pass build)
- [ ] Test it: `/test signed macos release` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review signed macos release`
- [ ] Document it: `/document signed macos release`

### 25. User & contributor docs · in-progress
Clear docs for people using switchyard and for people contributing to it, especially new adapters.
**Done when:** the user guide covers install, a quickstart and every MVP feature; the contributor guide covers the architecture, writing an adapter, running tests with the fake agent and the release process; docs live in the repo and are updated as features ship.
spec [0031](../specs/0031-user-contributor-docs.md) · code in `README.md`, `docs/user-guide.md`, `docs/guide/`, `docs/contributing.md`, `docs/agents/`, `apps/website`
- [x] Design it (spec): `/architect user & contributor docs`
- [x] Build it: `/develop user & contributor docs`
  - [x] README (AC-1)
  - [x] User guide (AC-2)
  - [x] Contributor guide (AC-3)
  - [x] Website (AC-5)
- [ ] Verify it: `/check verify user & contributor docs` (skipped in the one pass build)
- [ ] Test it: `/test user & contributor docs` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review user & contributor docs`
- [ ] Document it: `/document user & contributor docs`

## Slice 12: Distribution

### 34. Safe auto update · in-progress
The app keeps itself up to date without ever breaking a running task.
**Done when:** the app checks for updates, verifies each one's signature before installing, and rolls back a failed update; it never restarts while agents run without asking; you can turn checks off.
spec [0029](../specs/0029-safe-auto-update.md) · code in `apps/desktop/src-tauri/src/update.rs`, `apps/desktop/src/features/settings/updates.tsx`, `apps/desktop/src-tauri/tauri.conf.json`
- [x] Design it (spec): `/architect safe auto update`
- [x] Build it: `/develop safe auto update`
  - [x] Updater plugin with signature verification and the release feed (AC-1, AC-5)
  - [x] Check, install, guarded restart, rollback (AC-2, AC-3)
  - [x] Settings switch, banner, restart confirmation (AC-4)
- [ ] Verify it: `/check verify safe auto update` (skipped in the one pass build)
- [ ] Test it: `/test safe auto update` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review safe auto update`
- [ ] Document it: `/document safe auto update`

### 35. Linux & Windows support · in-progress
Bring switchyard to Linux and Windows with the same behavior as macOS.
**Done when:** installers exist for Linux and Windows; worktrees, terminals, notifications, secure storage and the sandbox work on each; CI runs the test suite on all three platforms.
spec [0030](../specs/0030-linux-windows-support.md) · code in `crates/sy-infra/src/sandbox.rs`, `crates/sy-infra/src/handoff.rs`, `apps/desktop/src-tauri/tauri.{linux,windows}.conf.json`, `.github/workflows/`
- [x] Design it (spec): `/architect linux & windows support`
- [x] Build it: `/develop linux & windows support`
  - [x] Linux bubblewrap sandbox and handoff (AC-1, AC-2)
  - [x] Linux and Windows bundle configs, Linux release job (AC-3)
  - [x] CI on Ubuntu, portable crates on Windows (AC-4)
  - [ ] Windows engine port, the next pass (AC-5, not built)
- [ ] Verify it: `/check verify linux & windows support` (skipped in the one pass build)
- [ ] Test it: `/test linux & windows support` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review linux & windows support`
- [ ] Document it: `/document linux & windows support`

## Deferred
- **Remote & mobile control**: optionally check on and steer agents on your own machine from another device; off by default, nothing exposed without consent · needs a decision
- **UI translations**: languages beyond English, built on the string catalog from feature 7
