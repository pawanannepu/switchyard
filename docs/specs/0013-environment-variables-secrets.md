# 0013. Project environment variables and secrets

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Each project can define environment variables that its setup scripts, run scripts and agents get. A variable is either plain (its value is stored in the database) or a secret (its value lives only in the macOS Keychain, and the database keeps just a reference). Secret values never travel back to the UI, never reach the logs or the diagnostics bundle, and are shown masked. Decided in one pass; choices marked **Assumed** are the recommended option.

## Requirements

- **AC-1**: Migration 5 adds spec 0002's `env_var` table: `id` (`env_`), `project_id`, `name`, `value?`, `secret_ref?`, `targets` (`scripts`, `agents`, `all`), `created_at`, `updated_at`; exactly one of `value` and `secret_ref` is set; `UNIQUE(project_id, name)`.
- **AC-2**: `env.set { project_id, name, value, secret, targets }` creates or replaces a variable. A secret's value goes to the Keychain (service `dev.switchyard.app`, account `env/<project id>/<name>`) and the row stores only the account; switching a secret to plain deletes its Keychain item. Names match `[A-Za-z_][A-Za-z0-9_]*`, at most 128 bytes, and may not start with `SWITCHYARD_`; values are at most 64 KiB.
- **AC-3**: `env.list { project_id }` returns every variable with `secret: true` and no value for secrets. `env.delete { project_id, name }` removes the row and its Keychain item.
- **AC-4**: At launch, variables whose targets include the run (agents for agent runs, scripts for setup and run scripts) are set in the process environment after the login environment and the workspace variables (spec 0012). Secret values are read from the Keychain then, and registered with the log scrubber (spec 0005) so they can't appear in engine logs.
- **AC-5**: The diagnostics bundle never contains a variable's value (secret or not): only global settings are in the snapshot, and `env_var` is not read by it.
- **AC-6**: The UI: an Environment section in project settings with a table (name, a masked value for secrets, targets), add, edit (a secret's value can be replaced, never shown) and delete; the value field for a secret is a password field.
- **AC-7**: A `Secrets` port in `sy-core`; `KeychainSecrets` in `sy-infra` (the `keyring` crate); devtools builds may use a `0600` file store with `SWITCHYARD_SECRETS=file` so tests never touch a keychain.

## Decision

Values that must stay secret go through a dedicated method that writes the Keychain from the engine, never through the generic project settings. The webview never receives a secret value back. **Assumed**: terminal output is not rewritten to mask secrets an agent prints (it would change saved byte offsets); the run log keeps byte exact output, protected by file modes, as spec 0002 records.

## Build plan

1. Migration 5, `AppStore` env methods, `Secrets` port, `KeychainSecrets` and the file store. (AC-1, AC-7)
2. `env.set`, `env.list`, `env.delete`. (AC-2, AC-3)
3. `EnvSource` for launches with scrubber registration. (AC-4, AC-5)
4. Project settings Environment section. (AC-6)

## Consequences

**Positive**: secrets never sit in plain text on disk or in the database.
**Negative**: the first read of a Keychain item may show a macOS prompt for an unsigned development build.
