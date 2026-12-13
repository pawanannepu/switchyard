# 0021. Signed macOS release pipeline

**Date**: 2026-12-12
**Status**: In Progress

## Summary

One command prepares a release and one tag push builds it. `pnpm release <version>` sets the version everywhere and checks that the changelog has notes for it. Pushing the tag runs a GitHub Actions workflow on macOS that builds the universal app with the engine inside, signs everything with your Developer ID, notarizes and staples it, checks the bundle against spec 0001's release proofs, and publishes a GitHub release with a DMG, the updater archive (spec 0028) and the notes. Until there is an Apple Developer account, releases are ad hoc signed instead (AC-6). Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: `pnpm release <x.y.z>` (`scripts/release.mjs`) sets the version in the root and desktop `package.json`, the Cargo workspace, and `tauri.conf.json`, refuses when `CHANGELOG.md` has no `## <x.y.z>` section, and prints the tag command. With `--tag` it commits the version change and creates the annotated tag `v<x.y.z>` (you push it).
- **AC-2**: `.github/workflows/release.yml` runs on a `v*` tag: installs both Rust macOS targets, builds the universal engine and `sy-signal` (`scripts/build-engine.mjs --release --universal`, never devtools), imports the Developer ID certificate from secrets into a temporary keychain, and runs `tauri build` for `universal-apple-darwin` with targets `app` and `dmg`, signing with `APPLE_SIGNING_IDENTITY` and notarizing through the App Store Connect API key (`APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_PATH`) (**Assumed**: API key notarization over an Apple ID password).
- **AC-3**: The workflow runs `scripts/release-check.mjs --require-team-id` on the built app (both archs, signed engine with the same Team ID, hardened runtime, no `dev.*` methods, no dev bridge) and fails the release on any failure, then staples and verifies with `spctl --assess`.
- **AC-4**: The GitHub release (draft, so you publish it) carries the DMG, the `.app.tar.gz` and its signature for the updater, `latest.json`, and the changelog section as notes.
- **AC-5**: Secrets the workflow needs: `APPLE_CERTIFICATE` (base64 .p12), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` (the key's text), `TAURI_SIGNING_PRIVATE_KEY` and its password (spec 0028). None are in the repo.

- **AC-6** (added 2026-12-13, decided by the owner: no Apple Developer account for now): Without the `APPLE_*` secrets the workflow still releases. The app is ad hoc signed, the release check runs without `--require-team-id`, and stapling and `spctl` are skipped; `codesign --verify` must pass either way. The README and the release notes say how to open the app past the macOS warning. With the secrets, AC-2 and AC-3 apply unchanged.
- **AC-7** (added 2026-12-13): `scripts/updater-manifest.mjs` writes `latest.json` for macOS and, from the Linux job, for `.deb` and AppImage. It refuses a file signed with a key other than the app's `plugins.updater.pubkey`. `pnpm release --tag` refuses while anything but the release's own files is uncommitted.
- **AC-8** (added 2026-12-14): The release workflow can be started by hand (`workflow_dispatch`). It builds, signs and checks all packages, keeps them as artifacts for three days, and creates no release.

## Build plan

1. `scripts/release.mjs` and `pnpm release`; `CHANGELOG.md`. (AC-1)
2. Bundle config: `app` and `dmg` targets. (AC-2)
3. The release workflow with signing, notarization, the release check, and the draft release. (AC-2 to AC-5)

## Consequences

**Positive**: a repeatable, signed, notarized build from a tag.
**Negative**: until there is an Apple Developer account, users meet a macOS warning on the first launch, and may be asked about their Keychain items after each update.
