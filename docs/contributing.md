# Contributing to switchyard

Thank you for helping. This guide covers how switchyard is built, how to run it, how to add an agent, how to test, and how releases work. switchyard is under the [Apache License 2.0](../LICENSE), and so is what you contribute. Design decisions live in [docs/specs](specs/); the feature plan lives in [docs/scope](scope/index.md).

## Architecture

Two processes ([spec 0001](specs/0001-stack-architecture/index.md)):

- **The engine** (`switchyardd`, Rust, tokio) owns everything that matters: agents and their PTYs, git, the SQLite database, secrets. It runs one instance per user and outlives the window.
- **The app** (Tauri 2) is a thin client: its Rust host relays JSON-RPC between the React UI and the engine over a user only Unix socket, and owns the window, menu bar item, notifications, the folder picker and updates.

Crates (`crates/`) and the rules between them, enforced by `pnpm boundaries:check`:

| Crate | Role |
|---|---|
| `sy-protocol` | Wire types, method table, error codes; generates `protocol.schema.json`, from which `packages/protocol-ts` is generated |
| `sy-client` | Paths, socket transport, the relay (used by the app host, the dev bridge, `sy-signal`, `sy-mcp`) |
| `sy-adapter-api` | The adapter contract: pure, synchronous, no I/O |
| `sy-core` | Domain and use cases; defines the ports (`Store`, `AppStore`, `Git`, `Pty`, `Sandbox`, `Secrets`, …); no OS code |
| `sy-infra` | Implements the ports: SQLite, git CLI, PTYs, the keychain, sandboxes, `gh` |
| `sy-adapters/*` | One crate per agent; depends only on `sy-adapter-api` |
| `sy-daemon` | The composition root and the socket server; product methods are in `src/api/` |
| `sy-signal`, `sy-mcp` | Helpers bundled beside the engine: agent hooks, and the agent facing MCP server |
| `sy-log` | Logging and redaction, used by every process |
| `sy-devbridge`, `sy-fake-agent` | For development and tests only, never in a release: the bridge Playwright connects through, and the scripted agent |

The UI (`apps/desktop/src`) is folder by feature (`features/<name>/`), with the design system in `ui/` ([design.md](../apps/desktop/design.md)) and every string in `i18n/`.

## Getting started

```bash
pnpm install
pnpm dev                 # builds the engine and helpers, then runs the app on your real data
pnpm dev:devtools        # same with the fake agent and the Load check screen, data in /tmp/sy-devtools
```

Useful commands (all in [AGENTS.md](../AGENTS.md)):

```bash
cargo build --workspace && pnpm build
cargo test --workspace && pnpm test
pnpm test:e2e            # Playwright through sy-devbridge (first: playwright install webkit)
pnpm check:all           # every check CI runs on macOS, with a summary at the end
pnpm stop:all            # stop what your projects run in a terminal (--list only shows it)
pnpm protocol:gen        # after changing sy-protocol
cargo fmt --all && cargo clippy --workspace --all-targets --all-features -- -D warnings
pnpm typecheck && pnpm lint && pnpm format:check
pnpm boundaries:check && pnpm protocol:check
```

## Adding a protocol method

1. Add the params and result types to `crates/sy-protocol/src/app.rs` (and register them at the end of the file), the name and its table row to `methods.rs`, and any error code to `error.rs`.
2. Handle it in `crates/sy-daemon/src/api/` and route it in `api/mod.rs`.
3. Run `pnpm protocol:gen`; the UI gets typed `engine.call("your.method", …)`.

## Writing an adapter

An adapter translates between switchyard and one agent CLI ([spec 0003](specs/0003-agent-adapter-contract-fake-agent/index.md)). It never does I/O: it describes what to run and interprets what the engine saw.

1. Create `crates/sy-adapters/<name>/` depending only on `sy-adapter-api`.
2. Implement `AgentAdapter`:
   - `id`, `display_name`, `capabilities` (launch, approvals, resume, events, and where status comes from: hooks, output patterns, or exit only);
   - `programs` (the only programs it may run), `detection_probes` and `interpret_detection` (ask the CLI; never read token files);
   - `launch`, returning a `LaunchPlan` (program, argument array, environment, files written to the run's launch dir, optional initial input) and a `RunDecoder`.
3. Implement `RunDecoder`: turn output chunks, hook calls (relayed by `sy-signal` from the agent's own hook system, see `hook_command`), ticks and the exit into `Report`s: status, approval requests, journal events (messages, commands, file changes), the session ref for resume, and usage.
4. Read the generic options the engine passes: `model`, `permission_mode` (`default`, `acceptEdits`, `plan`, `bypassPermissions`), `approvals` (`inbox` or `terminal`), `mcp_servers` and `plugins`. Run `sy_adapter_api::with_signal` over them before use.
5. Register it with one line in `crates/sy-daemon/src/main.rs`.

The Claude Code, Codex, Gemini and OpenCode adapters show hook based status and held approvals; the generic adapter shows pattern based status.

## Testing with the fake agent

`sy-fake-agent` is a scripted stand in for a real agent (spec 0003). In a `devtools` build, `dev.agent_run { agent_id: "fake", options: { script: [...] } }` launches it through the real path (PTY, hooks, approvals, logs), so engine tests never need a real agent or network. Engine tests run `switchyardd` with `SWITCHYARD_DATA_DIR=/tmp/sy-<random>`, `SWITCHYARD_LOGIN_ENV=inherit` and `SWITCHYARD_SECRETS=file`, and talk to it over the real socket (`crates/sy-daemon/tests/`). UI units use Vitest; end to end tests use Playwright against the Vite build through `sy-devbridge`.

## The docs and the website

The user guide is Markdown in `docs/guide/`, and reads the same on GitHub and on the website. The website ([apps/website](../apps/website/README.md)) is built from it:

```bash
pnpm website:dev         # http://localhost:4321, rebuilt as you edit
```

To add a page, write it in `docs/guide/` and list it in `apps/website/site.mjs` and `docs/user-guide.md`. Link to other pages as files (`review.md#merge`). A broken link, anchor or image fails `pnpm test`.

## Specs and scope

Every load bearing decision is a spec in `docs/specs/` (written with `/architect`), and every feature is a row in `docs/scope/`. Read the spec before changing a feature; if the change contradicts it, update the spec first.

## Releasing

1. Add a `## <version>` section to [CHANGELOG.md](../CHANGELOG.md). To test the release build first, push `main`, then on GitHub choose **Actions > Release > Run workflow**: it builds and signs everything and publishes nothing.
2. Commit everything else, then run `pnpm release <version> --tag`. It sets the version everywhere, commits it with the changelog, and tags.
3. `git push origin main v<version>` runs the release workflow: a universal macOS build, Linux packages, the updater feed, and a draft GitHub release.
4. Install from the draft, check it, and publish it. Publishing also rebuilds the website, so its download links point to the new release.

The workflow needs two repository secrets, `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, which sign updates. Generate the updater key once with `pnpm tauri signer generate` and put its public key in `apps/desktop/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). The workflow fails if the two don't match. Never lose or replace this key: installed apps refuse updates signed with another one.

The macOS app is ad hoc signed, so macOS blocks its first launch (the [README](../README.md#install) shows how to open it). To sign with a Developer ID and notarize instead, add `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` and `APPLE_API_KEY_P8` ([spec 0021](specs/0021-signed-macos-release.md)); the workflow uses them as soon as they exist.
