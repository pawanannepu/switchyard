# 0005. Logging and diagnostics: one redacting log pipeline for every process, and a diagnostics bundle you preview and save by hand

**Date**: 2026-11-28
**Status**: In Progress

## Summary

This spec sets one logging convention for the engine, the app host and the React UI. It also adds a diagnostics bundle: a zip of recent logs and system facts that you export, look through and share yourself. Every log line passes through a shared scrubber (a filter that masks anything shaped like a secret) before it reaches disk. A typed wrapper and a short "never log" list keep secrets out of log fields in the first place. The bundle masks your username, hostname and home folder. It never holds run output, prompts or env values, it is built even when the engine is down, and nothing leaves your Mac unless you send it.

## Requirements

**User stories**:
- As a switchyard user hitting a bug, I want to export a diagnostics bundle and see exactly what's in it, so I can attach it to an issue without worrying that a token or my private details leak.
- As a user whose engine just crashed, I want the bundle to still work, so the logs from the crash aren't lost to me.
- As a user about to reproduce a problem, I want to turn on detailed logging from the app, without env vars or restarts, and have it switch itself off later.
- As the maintainer reading a bundle, I want every error logged with its full cause chain and the ids it concerns, so I can debug from the log alone.
- As a contributor, I want one obvious way to log, and CI to tell me when I break it.

**Acceptance criteria**:

*Log files*

- **AC-1**: **Sinks and format.** The engine writes `engine.log` and the app host writes `app.log` in the logs dir (`~/Library/Logs/dev.switchyard.app/`, or `<data dir>/logs` when `SWITCHYARD_DATA_DIR` is set). The dir is created `0700` (as `sy-client` already does). Every log file is created `0600`, and an existing one is set to `0600` when opened (old files were `0644`). Rotated files keep their mode. Each line is `<UTC time> <LEVEL> <span context>: <target>: <message> <key=value fields>`. The time is RFC 3339 UTC to the millisecond (`2026-11-28T10:15:30.123Z`). The level is right aligned to 5 characters (`" INFO"`, `" WARN"`, `"ERROR"`), as `tracing` formats it. The span context is `rpc{connection_id=3 request_id=17 method="run.attach"}:`, and with no span it's left out with no extra space. There's no ANSI colour. One event that spans several lines is still one write. `sy-devbridge` uses the same format, on stderr only. The engine still mirrors to the terminal when its stderr is a TTY (a real terminal), through the same scrubber.
- **AC-2**: **Rotation.** Before a write that would take a log past 10 MiB (10485760 bytes), the file rotates: `.5` is deleted, `.4` to `.1` shift up by one, the current file becomes `.1`, and a new file is opened. That gives at most six files per log (about 60 MiB). Rotation happens only while holding `File::try_lock` on `<logs dir>/<name>.lock` (created `0600`, held only for the rotation itself). Under the lock, the writer checks the path's real size again. If the file at the path is smaller than its own count (another process already rotated), it reopens the path and doesn't rotate. A writer that fails to get the lock keeps appending (with `O_APPEND`), and tries again once it has written another 1 MiB of its own. A log already over 10 MiB at start rotates before its first write. The engine starts its file logging only after it holds `engine.lock`. Before that, and in an engine that exits "already running", it logs to stderr only. At each engine spawn the launcher renames `engine.stderr.log` to `engine.stderr.log.1` (replacing it) when it is over 1 MiB. `engine.stderr.log` is the one log not written through `sy-log`: it's scrubbed only when bundled, and capped only at spawn.
- **AC-3**: **Levels.** The default filter is `info` for every target. `SWITCHYARD_LOG` (any `EnvFilter` directive), read at process start, replaces that default for the engine and for the app host. Each level means what the level policy in *Standard definition* says. **Detailed** logging is the start filter with `sy_core=debug,sy_infra=debug,sy_daemon=debug,sy_client=debug,sy_log=debug,sy_adapter_api=debug,sy_adapter_claude=debug,sy_adapter_fake=debug,switchyard_lib=debug` added after it. A target the start filter already sets to `debug` or `trace` keeps its level, so Detailed never lowers anything. A new adapter crate adds its target to this list (one line in `sy-log`). Detailed never turns on `trace`, and never turns on `debug` for third party crates.
- **AC-4**: **Detailed logging toggle.** The macOS Help menu has a **Detailed Logging** checkmark item. Turning it on or off applies at once, with no restart. The host reloads its own filter, and when the engine is connected it calls `log.set_detailed { on }`. Turning it off restores each process's start filter (AC-3). `engine.info` reports `log_detailed`. Each change logs one info line in the process that changed (`detailed logging on`/`off`). An engine always starts with it off. When the host connects to a new engine (a new pid), it sets its own filter and the checkmark to that engine's `log_detailed`. The host also reads `engine.info.log_detailed` again each time the Help menu opens, so a change made by another client shows. The checkmark is always set from the value the toggle returns, never from the click itself (the menu flips it on click). While the engine is down, the toggle changes only the host. There's no timer, and the setting is never stored.

*Redaction*

- **AC-5**: **Prevention.** No log field, message or span holds any of these: an environment variable value; a prompt or other task input; agent output bytes; a process argument list or command line; file contents; a Keychain value; whole RPC params or results; a panic payload. `sy_log::Redacted<T>` prints `[redacted]` for both `Debug` and `Display`, and is not `Serialize`. The login environment's values (`sy-infra` login env capture) and every secret value read from the Keychain are held as `Redacted<String>`.
- **AC-6**: **Scrubber.** Every formatted event, in every sink of the engine, the host (UI lines included) and `sy-devbridge`, passes through `sy_log::scrub` before it's written. Scrubbing runs on the background writer thread, never on the thread that made the log call. `scrub` makes one pass. It first finds every registry match and every built in pattern match, then keeps the leftmost match at each place (registry first, then table order, when two start at the same byte) and drops any match that overlaps one already kept. Then it writes each kept match's replacement template from *Scrubber patterns*. So nothing it writes is matched again, and each secret is counted once. Every value in the secret registry (8 or more bytes long, held with its `Debug` escaped form too) is replaced by `[redacted:secret]`. After each login environment capture, the engine registers the value of every variable whose name matches the secret name rule. After scrubbing, a whole formatted event (prefix included) longer than 16384 bytes is cut to 16384 bytes on a UTF-8 boundary. Then ` [truncated <n> bytes]` is added, where `n` is the number of bytes removed, and the event keeps its final newline.
- **AC-7**: **Errors.** Every logged error uses the field `err = %sy_log::chain(&e)`. That prints the error and each `source()` in order, joined by `: `. No log field is named `error` or `e`. The panic hook (spec 0004, AC-11) keeps the payload out and logs only the location and run id. The engine's fatal startup error (`engine failed`) is logged through `tracing` while the log guard is still alive (the guard is held in `main`, so today's lost line reaches `engine.log`), then printed to stderr.
- **AC-8**: **Fields and spans.** Every log call uses the canonical field names in *Standard definition*. The list is open: a new concept may get a new name, but a concept the list names always uses that name. Each JSON-RPC request the engine handles runs inside an info level `rpc` span with `connection_id`, `request_id` (absent for a notification) and `method`. Each run's supervision tasks run inside an info level `run` span with `run_id`. Every existing call site in `crates/` and `src-tauri` is migrated: no field named `run`, `connection`, `task` or `project` remains, and no error is logged as plain `%err` or `?err`.
- **AC-9**: **UI logs.** `apps/desktop/src/log.ts` exports `log.error(message, error?)` and `log.warn(message, error?)`. Those calls, and uncaught `error` and `unhandledrejection` events, reach `app.log` through the Tauri command `log_ui` at target `ui`, at their own level. The message is cut to 2048 bytes and the stack to 8192, each on a UTF-8 boundary with the AC-6 ` [truncated <n> bytes]` marker. The stack goes into a `stack` field. The host accepts at most 20 UI lines per fixed 10 second window, which starts with the first line after the last window ended. Past that it drops them. The first `log_ui` call after a window that dropped lines first writes one warn line, `ui log lines dropped count=<n>`. A count is never written if no later line arrives, which is accepted. In a dev build the UI also writes to the devtools console.

*Diagnostics bundle*

- **AC-10**: **Entry points.** **Export Diagnostics…** in the Help menu, and an **Export diagnostics** button on Home's engine `stopped` and `failed` states, open the export dialog. The menu item first shows and focuses the main window. It also sets a host side `export_requested` flag before it sends `diagnostics:open`. When the UI mounts, it calls `diagnostics_take_request` and opens the dialog if the flag was set, so a click made before the UI loaded is not lost. Opening the dialog calls `diagnostics_prepare` with a fresh `request_id`, and the dialog shows a busy state until it answers. When the dialog has closed, or a newer prepare was started, the UI discards a late answer with `diagnostics_discard`. A menu click while the dialog is open just focuses it.
- **AC-11**: **Contents.** A prepared bundle holds `README.txt`, `system.json`, `engine.json` (only when the engine answered `diagnostics.snapshot`), and under `logs/` every present file named `engine.log`, `engine.log.1` to `.5`, `app.log`, `app.log.1` to `.5`, `engine.stderr.log` or `engine.stderr.log.1`, subject to AC-13. It never holds run logs, the database or backups, crash reports, environment values, prompts, or any file outside the logs dir.
- **AC-12**: **Engine down.** When the engine isn't connected, or `diagnostics.snapshot` doesn't answer within 3 seconds, or answers with an error, the bundle is still prepared without `engine.json`. `README.txt` gives the reason:
  - `not running`: the host's connection state is `stopped` or `failed`.
  - `reconnecting`: the state is `starting` or `connecting`.
  - `timed out after 3 s`.
  - `engine too old for diagnostics`: the snapshot answered `MethodNotFound`.
  - `error: <message>`, for any other error. The message goes through the scrubber and the identity masker like every other text.
- **AC-13**: **Log budget.** All of `logs/` together is at most 20 MiB (20971520 bytes), measured after redaction. That includes the cut marker line, but not `README.txt`, `system.json` or `engine.json`. Files are taken newest first by modified time, with ties broken by name, descending. Each file is read, decoded (invalid UTF-8 bytes become U+FFFD) and scrubbed one at a time, and reading stops once the budget is full. Whole files are added while they fit. The first file that doesn't fit is cut to its newest events, at an event boundary (a line that starts with a timestamp; for `engine.stderr.log`, a line boundary), to fill what's left. It starts with the line `[earlier lines left out]`. If what's left can't hold the marker plus one event, that file is left out too. Every older file is left out, and `README.txt` lists it with its size on disk. A file that disappears or can't be read during the build is skipped and named in `README.txt`.
- **AC-14**: **Identity masking.** Every file of the bundle (logs, JSON, README) goes through the scrubber again, one log event at a time. Then, in this order:
  1. The home dir path, both as given and in its resolved real path form, is replaced by `~` (matched case insensitively, since APFS is case insensitive).
  2. Your username (the home dir's last component, and `$USER` when set and different) is replaced by `<user>` wherever it appears as a whole token: `(?<![A-Za-z0-9_])<name>(?![A-Za-z0-9_])`, case sensitive. This happens only when the name has 3 or more characters, so a 2 character name is masked only through the home path.
  3. The host names are replaced by `<host>` the same way: the `uname` node name, its first dot separated label, and `scutil --get ComputerName` and `scutil --get LocalHostName` (each run as an argument array with a 2 s timeout, skipped on failure).

  Each mask counts under its kind: `home`, `user` or `host`. Repo paths below `~`, and project and branch names, stay as they are. The log files on disk are never rewritten.
- **AC-15**: **Preview.** The dialog lists every file with its path, its size after redaction, and a checkbox. `README.txt` and `system.json` are always included and their checkboxes are disabled. Choosing a file shows its redacted text in a read only viewer, one page at a time, with a **Show more** button until the end. A page is 262144 bytes of the redacted text, starting at a byte offset and ending on the last UTF-8 character boundary at or before the limit. `next_offset` is `null` at the end. A page may end in the middle of a line, and the next page continues it. Unticking a file leaves it out of the save. A note above the list says that the contents were masked automatically, and that repo paths and branch names stay readable. The dialog is a modal (`role="dialog"`, `aria-modal`, labelled by its title). Focus is trapped inside, Escape and Cancel close it, and focus returns to what opened it. Every control can be reached and used by keyboard, and every string lives in `strings.ts`.
- **AC-16**: **Save.** **Save…** opens the native save dialog with the default name `switchyard-diagnostics-<YYYYMMDDTHHMMSSZ>.zip` (the prepare time, UTC) in `~/Downloads`. When the chosen name has no `.zip` extension, it's added. The native dialog asks before replacing a file, and the rename then replaces it. The host writes the zip (deflate) to `<chosen path>.partial`, created `0600`, then renames it to the chosen path. One mutex guards the staged bundle, so a save, a read, a prepare and an expiry never overlap. A save counts as a touch at its start and at its end. Cancelling the dialog writes nothing and keeps the dialog open. When the write fails, the partial file is removed and the error message is shown, and the staged bundle stays so you can pick another place. On success the dialog shows the saved path and a **Show in Finder** button (`open -R <path>`).
- **AC-17**: **README.** `README.txt` holds: when the bundle was made (UTC), the app and engine versions, every included file with its size, the count of masks per kind found while building this bundle (never a value; the scrubber kinds plus `home`, `user`, `host`, with a note that log lines already masked when written aren't counted again), the files you left out, the older log files left out by the budget, the engine unavailable reason (if any), and a fixed paragraph. That paragraph says the bundle never holds run output, prompts, environment values, Keychain values or the database, and that nothing was sent anywhere.
- **AC-18**: **Nothing sent.** The feature adds no network code. A staged bundle lives only in the host's memory. It is dropped when the dialog closes, when a new `diagnostics_prepare` replaces it, or after 30 minutes without a read or save. Only one staged bundle exists at a time.
- **AC-19**: **Engine snapshot.** `diagnostics.snapshot` returns the fields in *Value sourcing*. With storage not `ok`, `counts` and `settings` are `null` and `storage` gives the status. `diagnostics.snapshot` and `log.set_detailed` are answered in every storage state. They never go through the store gate in `dispatch`. It never runs a fresh agent detection. It reports what `agent.list` would return.

*Enforcement*

- **AC-20**: **CI.** `clippy.toml` bans `std::println`, `std::print`, `std::eprintln`, `std::eprint` and `std::dbg` through `disallowed-macros`. The allowed exceptions are in *Standard definition*. (The ban doesn't catch `write!` to `std::io::stderr()`. Review covers that.) ESLint's `no-console` is an error everywhere in `apps/desktop/src` except `log.ts`. The scrubber has one unit test per pattern (a match is masked, a near miss isn't). The leak tests in *Critical test scenarios* pass.

## Decision

**Chosen option**: Option 1: a shared `sy-log` crate that every Rust binary initialises (one format, size rotation, a scrubber on every sink), typed prevention plus a migration of every existing call site, and a diagnostics bundle built only by the app host from the log files plus an optional engine snapshot.

All logging goes through `sy-log`. Secrets are kept out by type and by rule, and masked by pattern as a last line. The bundle is assembled in host memory, previewed in an accessible modal, and written as a zip only to a path you pick.

**Implementation skills**: `rust-best-practices` (`apollographql/skills`, `.claude/skills/rust-best-practices/`) · `rust-error-handling` (`po4yka/rust-skills`, `.claude/skills/rust-error-handling/`: `sy_log::chain`, error fields) · `tokio-patterns` (`geoffjay/claude-plugins`, `.claude/skills/tokio-patterns/`: the snapshot timeout, staged bundle expiry) · `tauri-v2` (`pedronauck/skills`, `.claude/skills/tauri-v2/`: menu, dialog plugin) · `tauri-ipc` (`full-stack-skills/tauri-skills`, `.claude/skills/tauri-ipc/`: the commands and the `diagnostics:open` event) · `tauri-security` (`full-stack-skills/tauri-skills`, `.claude/skills/tauri-security/`: the new `allow-*` permissions) · `typescript-pro` (`jeffallan/claude-skills`, `.claude/skills/typescript-pro/`) · `accessibility-engineering` (`addyosmani/agent-skills`, `.claude/skills/accessibility-engineering/`: the modal dialog) · `vitest` (`antfu/skills`, `.claude/skills/vitest/`)

## Rationale

Reasoning and options: see [rationale.md](rationale.md).

## Standard definition

**Canonical pattern**:

```rust
// Engine, host and dev bridge binaries: one call at start, keep the guard until exit.
let _log = sy_log::init(sy_log::Config {
    logs_dir: &paths.logs_dir,
    file_name: "engine.log",             // "app.log" in the host; None in sy-devbridge (stderr only)
    terminal: std::io::stderr().is_terminal(),
})?;

// An event: plain lowercase message, no trailing period, canonical field names, ids with %.
tracing::info!(run_id = %run, status = %status, end_reason = ?reason, "run ended");

// An error: always the full chain.
if let Err(e) = store.transition_run(&run, to).await {
    tracing::error!(run_id = %run, err = %sy_log::chain(&e), "run transition failed");
}

// A secret value in a type: never printable.
pub struct LoginEnv { vars: BTreeMap<String, sy_log::Redacted<String>> }

// A value that must be masked wherever it shows up later.
sy_log::secrets().register(token.expose());
```

```ts
// UI: the only way to log.
import { log } from "../log.ts";
log.error("attach failed", error);
```

**Level policy**:

| Level | Use for | Examples |
|---|---|---|
| `error` | Something failed that you will notice, or that loses work or data | storage degraded, run ended with `supervisor_error`, panic, engine start failed |
| `warn` | Something went wrong and was handled (fallback, retry, skip); worth a look if it repeats | fallback login PATH, slow store command, refused connection, invalid setting skipped |
| `info` | Lifecycle and rare state changes. An idle engine writes no more than about 20 lines an hour, and a run adds a handful, never one per output chunk | start and stop, migration applied, backup written, run started and ended, limit stop, sweep summary, detailed logging on or off |
| `debug` | Per connection and per request detail, decisions, timings | client connected, RPC method with `duration_ms`, detection results |
| `trace` | Hot paths | each store command, each output batch |

**Canonical field names**: `run_id`, `task_id`, `project_id`, `workspace_id`, `approval_id`, `agent_id`, `event_id`, `connection_id`, `request_id` (ids always as `%id`). Then `method`, `status`, `end_reason`, `pid`, `pgid`, `exit_code`, `signal`, `path`, `count`, `reason`, `limit`, `threshold`, `observed`, `err`. Units go in the name: `duration_ms`, `bytes`, `*_bytes`, `*_ms`. Counts of a named thing use that noun (`removed`, `pruned`, `expired`). `?value` (Debug) only for enums and ids, never for a struct that carries user data.

**Replaces**:
- Two copies of `logging.rs` (engine, host) and an inline `fmt()` in `sy-devbridge`, with no rotation and no redaction.
- `run = %id`, `connection = id`, `task = ...`, `project = ...` field names.
- `%err` and `?err`, which print only the top error, and `"... {err:#}"` formatted into the message.
- `println!`/`eprintln!` for diagnostics outside the allowed spots.
- Local time or uptime timestamps (`fmt` defaults).

**Enforcement**:
- Clippy `disallowed-macros` in `clippy.toml` (AC-20), run in CI with `-D warnings`.
- ESLint `no-console` (AC-20).
- Types: `Redacted<T>` for secret values, and no `Serialize` on it, so a secret can't slip into a DTO either.
- The scrubber on every sink, which makes a missed rule a masked line rather than a leak.
- Leak tests over the real socket (*Critical test scenarios*) and the scrubber's pattern unit tests.
- Field names and the never log list are checked in review. The marker tests catch the most expensive misses.

**Rollout**: one migration inside this feature (build plan task 8). Every existing call site is brought in line before the feature is `done`.

**Exceptions**:
- `println!`/`eprintln!` stay allowed in the places below, each with an `#[allow(clippy::disallowed_macros)]` and a comment:
  - `crates/sy-daemon/src/main.rs` and `apps/desktop/src-tauri/src/main.rs`, for `--version` output and a fatal error after it was logged (on that function).
  - `sy-devbridge`'s `main`, which prints its `{port, token}` handshake on stdout.
  - `apps/desktop/src-tauri/build.rs` and any build script, for `cargo:` directives.
  - All of `sy-fake-agent` and `sy-signal`, and the `gen-schema` bin, whose stdout is their interface (crate or bin level).
  - Tests.
- Run output logs (`runs/<run_id>.log`, spec 0002) are data, not logs. They stay byte exact and are never scrubbed or rotated by `sy-log`.

## Feature design

### Runtime shape

- **`sy-log`** (new crate, depends on no workspace crate). Default features give `Redacted<T>`, `chain`, `scrub` (returning the text and its mask counts per kind), `secrets()` (the registry) and the patterns, using `regex` and `aho-corasick` (both already in the lockfile). Feature `init` adds `Config`, `init`, `RotatingFile`, the UTC timer, the reload handle (`set_detailed(bool)`, `detailed() -> bool`) and a `testing` module (`capture()` for unit tests, `assert_no_marker(logs_dir, marker)` for integration tests), using `tracing-subscriber` (`env-filter`, `fmt`, `time`, `registry`, `reload`) and `tracing-appender`. `sy-core` and `sy-infra` use the default features; `sy-daemon`, `src-tauri` and `sy-devbridge` use `init`.
- **Pipeline**: `registry` → `reload::Layer<EnvFilter>` → one `fmt::Layer` per sink. Each sink's writer is `tracing_appender::non_blocking` (lossy, with the default buffer, so a full buffer drops lines rather than blocking a run). Each formatted event is one message to it. On the worker thread, a `ScrubWriter` scrubs the event, applies the 16 KiB cap, and writes to the `RotatingFile` (file sink) or to stderr (terminal sink). So the caller pays only for formatting.
- **`RotatingFile`** (`io::Write`): tracks the current length (the file length at open, plus bytes written) and rotates per AC-2 under the `.lock` file. It creates files `0600` and sets that mode on an existing file it opens. That's the one `cfg(unix)` use in `sy-log`. The dir comes from `sy-client`'s `ensure_dirs`.
- **Engine start order**: `main` holds the log guard. It calls `sy_log::init` with the file sink detached: the global subscriber can be set only once, so the sink exists but holds no file. Lines from that point go only to stderr, which the launcher's `engine.stderr.log` catches. Then `main` takes `engine.lock`, and only then calls `guard.attach_file()`, which opens the `RotatingFile` (AC-2). An engine that finds the lock taken never attaches. A fatal error is logged, then the guard drops, then it's printed (AC-7).
- **Registration sites**: `sy-infra` login env capture registers values whose names match the secret name rule (see below). Feature 14 (project env vars) registers each Keychain value it reads. The registry dedupes, ignores anything shorter than 8 bytes, and holds at most 1024 values. When full, it drops the oldest and logs one warn the first time. It never removes a value otherwise, so a value from an earlier env capture stays masked. Its `Debug` prints only the count. A change rebuilds one `aho-corasick` automaton (leftmost longest) over the values and their `Debug` escaped forms, behind an `RwLock`. Other encodings (URL, base64, JSON escaped beyond `Debug`) are out of scope.
- **Engine**: `dispatch` wraps each request in the `rpc` span, and `sy-core::agents` wraps each run's driver, monitor and waiter in the `run` span. The new methods are `diagnostics.snapshot` and `log.set_detailed`, plus `dev.log` (devtools only). `engine.info` gains `log_detailed`.
- **Host** (`src-tauri`): a new `diagnostics` module holds the builder, the in memory `StagedBundle` and the `diagnostics_*` commands. A new `menu` module holds the Help submenu. `launcher.rs` rotates `engine.stderr.log`. `log_ui` lives in `logging.rs`.
- **UI**: `log.ts`; `diagnostics/ExportDialog.tsx` (with the file list, viewer and save states); a listener for the host event `diagnostics:open`; the button on Home's `stopped` and `failed` states; global `error` and `unhandledrejection` handlers in `main.tsx`.

### Scrubber patterns

All matches are found on the whole event, then merged per AC-6. The leftmost match wins, and when two start at the same byte, the registry wins, then table order (which is why `anthropic_key` sits above `openai_key`). The template is the replacement text (`regex` syntax, so `${1}` is capture group 1).

| Kind | Pattern (Rust `regex`) | Replacement template |
|---|---|---|
| `secret` (registry) | the registered values, via `aho-corasick` | `[redacted:secret]` |
| `private_key` | `(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.{0,8192}?(-----END [A-Z ]*PRIVATE KEY-----\|\z)` | `[redacted:private_key]` |
| `anthropic_key` | `\bsk-ant-[A-Za-z0-9_\-]{20,}` | `[redacted:anthropic_key]` |
| `openai_key` | `\bsk-(proj-\|svcacct-)?[A-Za-z0-9_\-]{20,}` | `[redacted:openai_key]` |
| `google_api_key` | `\bAIza[0-9A-Za-z_\-]{35}` | `[redacted:google_api_key]` |
| `github_token` | `\b(gh[pousr]_[A-Za-z0-9]{36,}\|github_pat_[A-Za-z0-9_]{22,})` | `[redacted:github_token]` |
| `aws_access_key` | `\b(AKIA\|ASIA)[0-9A-Z]{16}\b` | `[redacted:aws_access_key]` |
| `slack_token` | `\bxox[abprs]-[A-Za-z0-9\-]{10,}` | `[redacted:slack_token]` |
| `jwt` | `\beyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}` | `[redacted:jwt]` |
| `bearer` | `(?i)\b(bearer)\s+[A-Za-z0-9._~+/=\-]{16,}` | `${1} [redacted:bearer]` |
| `url_userinfo` | `(?i)\b([a-z][a-z0-9+.\-]*://)[^/\s:@]+(:[^/\s@]+)?@` | `${1}[redacted:url_userinfo]@` |
| `secret_assignment` | `(?i)(["']?)\b((?:--)?[A-Z0-9_\-]*(?:TOKEN\|SECRET\|PASSWORD\|PASSWD\|API[_\-]?KEY\|PRIVATE[_\-]KEY\|ACCESS[_\-]KEY\|CREDENTIAL)[A-Z0-9_\-]*)(["']?)(\s*[=:]\s*)("(?:[^"\\]\|\\.)*"\|'[^']*'\|[^\s"',;]+)` | `${1}${2}${3}${4}[redacted:secret_assignment]` |

`secret_assignment` skips a match whose name ends in `_TOKENS`, `_TOKEN_COUNT`, `TOKENS` or `_COUNT`, or whose value is only digits. That keeps counters like `max_tokens=4096` readable. `url_userinfo` masks the user only form (`https://<token>@github.com`) too, but leaves `ssh://git@host` alone: `git` and other names under 8 characters with no `:` part are kept. The `regex` crate has no look behind, so these two checks run in code after the match. Each has a unit test.

**Secret name rule** (for the login env registration): the variable name, uppercased, contains `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD`, `API_KEY`, `APIKEY`, `PRIVATE_KEY`, `ACCESS_KEY` or `CREDENTIAL`, or is `AUTH`, starts with `AUTH_`, or ends with `_AUTH` or `_AUTHORIZATION`. Names containing `AUTHOR` and `SSH_AUTH_SOCK` are excluded.

A `RegexSet` and the `aho-corasick` automaton check each event first, so a clean line costs two scans and no allocation.

### Data model sketch

No database change and no migration. Detailed logging is process memory only (AC-4). The staged bundle is host memory only:

| Type (host, in memory) | Fields |
|---|---|
| `StagedBundle` | `id` (random 128 bit hex), `request_id` (from the UI), `created_at` (UTC), `engine: Included \| Unavailable { reason }`, `files: Vec<StagedFile>`, `left_out: Vec<(name, bytes)>` (budget), `mask_counts: BTreeMap<kind, u32>`, `last_touched` (monotonic) |
| `StagedFile` | `path` (in zip, e.g. `logs/engine.log.1`), `kind` (`readme`, `system`, `engine`, `log`), `text` (redacted, UTF-8), `fixed: bool` (README and system) |

### State transitions

- Staged bundle: `none` → `prepared` (`diagnostics_prepare`) → `saved` (stays `prepared`, so you can save again) · → `none` on `diagnostics_discard`, dialog close, a new prepare, or 30 minutes after `last_touched`.
- Detailed logging (per process): `off` ⇄ `on` (toggle). The engine goes to `off` at every start.

### API surface

Engine protocol (in `sy-protocol`, all `compatible hello`; then `pnpm protocol:gen`):

| Method | Kind | Params | Result | Errors |
|---|---|---|---|---|
| `diagnostics.snapshot` | request | `Empty` | `DiagnosticsSnapshot` (fields below) | none of its own |
| `log.set_detailed` | request | `{ on: bool }` (req) | `{ detailed: bool }` | `InvalidParams` |
| `engine.info` (changed) | request | | adds `log_detailed?: bool` | |
| `dev.log` (devtools only) | request | `{ level: "error"\|"warn"\|"info", message: string }` | `Empty` | `InvalidParams` |

Tauri commands. Each is listed in `build.rs`'s `AppManifest::commands` (otherwise the ACL refuses it), and has its own `allow-*` permission in `capabilities/default.json`, for the main window only. The capability description is updated to say the UI gets redacted bundle text, never file access. The dialog plugin is called only from Rust and gets no webview permission.

| Command | Inputs | Output | Errors (string codes) |
|---|---|---|---|
| `log_ui` | `level: "error"\|"warn"`, `message: string`, `stack?: string` | `()` | none (dropped silently when over the rate) |
| `log_set_detailed` | `on: bool` | `{ detailed: bool, engine_applied: bool }` | none |
| `diagnostics_take_request` | none | `{ requested: bool }` (reads and clears the menu's `export_requested` flag) | none |
| `diagnostics_prepare` | `request_id: string` (UI generated, echoed back) | `{ request_id, id, created_at, engine: { included: true } \| { included: false, reason }, files: [{ path, bytes, fixed }], left_out: [{ name, bytes }], skipped: string[] }`. Runs on `spawn_blocking`, never on the main thread. `bytes` is redacted size for included files, size on disk for `left_out` | `logs_unreadable` (the logs dir itself can't be listed) |
| `diagnostics_read` | `id`, `path`, `offset: number` (a byte offset into the redacted text) | `{ text, next_offset: number \| null, total_bytes }` (pages per AC-15) | `stale`, `not_found`, `bad_offset` (not on a page start this command returned, or past the end) |
| `diagnostics_save` | `id`, `exclude: string[]` | `{ saved: string \| null }` (null when the save dialog was cancelled) | `stale`, `fixed_excluded`, `write_failed: <message>` |
| `diagnostics_reveal` | `path` | `()` (runs `open -R <path>` as an argument array) | `reveal_failed` (also for any path not in the host's in memory list of paths saved this session) |
| `diagnostics_discard` | `id` | `()` | none |

Host to UI event: `diagnostics:open` (no payload), sent by the Help menu item.

Menu: the macOS app menu gains a **Help** submenu with **Detailed Logging** (`CheckMenuItem`, id `detailed_logging`) and **Export Diagnostics…** (id `export_diagnostics`).

### Value sourcing

| Action | Value | Source |
|---|---|---|
| Any log line | time | `SystemTime::now()` formatted UTC by the `sy-log` timer |
| Any log line | span fields | the `rpc` span (`connection_id` from the server's connection counter, `request_id` from the JSON-RPC `id`, `method`), the `run` span (`run_id`) |
| Rotation | size | `RotatingFile` length (file length at open + bytes written) |
| Detailed toggle | engine state | `sy_log::detailed()` in the engine, returned by `log.set_detailed` and `engine.info.log_detailed` |
| Detailed toggle | menu checkmark | host's `sy_log::detailed()`, set from `engine.info.log_detailed` on each connect to a new engine pid |
| Detailed toggle | start filter to restore | the filter built at `init` (`SWITCHYARD_LOG` or `info`), kept in the reload handle |
| `log_ui` | level, message, stack | the command args (from `log.ts` or the global handlers' `ErrorEvent.message`, `error.stack`, `PromiseRejectionEvent.reason`) |
| `log_ui` | rate window | a host side counter, reset every 10 s (monotonic) |
| Secret registry | values | `sy-infra` login env capture (names matching the secret name rule); feature 14 Keychain reads |
| `DiagnosticsSnapshot` | `engine_version`, `pid`, `protocol` | as in `engine.info` |
| `DiagnosticsSnapshot` | `started_at`, `uptime_ms` | the engine's start time (Unix ms, the same value restart reconcile uses as the engine start time in spec 0002, AC-6, read once in `sy-daemon` at start) and an `Instant` taken then |
| `DiagnosticsSnapshot` | `storage` | `StorageInfo` as in `engine.info` (status, schema version) |
| `DiagnosticsSnapshot` | `login_env` | `LoginEnvInfo` as in `engine.info` (status and fallback reason, no values) |
| `DiagnosticsSnapshot` | `log_detailed` | `sy_log::detailed()` |
| `DiagnosticsSnapshot` | `open_file_limit` | the `u64` `raise_nofile_limit` returned in `main` (spec 0004, AC-13), passed into the engine state at start. `null` when it failed, and the string `"unlimited"` for `u64::MAX` |
| `DiagnosticsSnapshot` | `agents` | the same `Vec<AgentInfo>` `agent.list` returns (cached detection, no probe) |
| `DiagnosticsSnapshot` | `counts` | new `Store::diagnostics_counts()`, giving `{ projects, archived_projects, tasks, archived_tasks, workspaces, runs: { <status>: n } (every run status key from spec 0002, 0 when none), pending_approvals }` from `COUNT(*)` queries. `projects` and `tasks` count only unarchived rows. `null` when storage isn't `ok` |
| `DiagnosticsSnapshot` | `live_runs` | the run hub's live run count (as `engine.info.running_agents`) |
| `DiagnosticsSnapshot` | `settings` | every global `setting` row (`key`, JSON `value`), each value cut to 1024 bytes, at most 500 rows. Spec 0002 keeps secrets out of that table, and the bundle scrubs it again. `null` when storage isn't `ok` |
| `system.json` | `app_version` | `tauri::AppHandle::package_info().version` |
| `system.json` | `os_version`, `os_build` | `sw_vers -productVersion` and `sw_vers -buildVersion`, run as argument arrays with a 2 s timeout, else `null` |
| `system.json` | `arch` | `std::env::consts::ARCH` |
| `system.json` | `data_dir`, `logs_dir` | `sy_client::EnginePaths` (masked per AC-14) |
| `system.json` | `data_dir_free_bytes` | `rustix::fs::statvfs(data_dir)`: `f_bavail * f_frsize` |
| `system.json` | `engine_connected`, `detailed_logging`, `created_at` | the host's engine connection state, the host's `sy_log::detailed()`, the prepare time |
| Bundle | username | the last component of the home dir (`dirs::home_dir()`); also `$USER` when set and different |
| Bundle | hostname | `rustix::system::uname().nodename()` and its first label; `scutil --get ComputerName` and `--get LocalHostName` |
| Bundle | home real path | `std::fs::canonicalize(home_dir)` |
| Expiry, rate window | time | `std::time::Instant` behind a small host `Clock` trait in `src-tauri` (a test clock in unit tests) |
| Bundle | file order and budget | each log file's modified time; the constant 20 MiB |
| Bundle | mask counts | counts returned by `scrub` and the identity masker while building |
| Save | default file name | `created_at` as `YYYYMMDDTHHMMSSZ` |
| Save | target path | the native save dialog (`tauri-plugin-dialog`) |

### Key invariants

- No secret value reaches a log file or a bundle in clear text, from any process.
- Every byte `sy-log` writes to `engine.log`, `app.log` or stderr has passed through `scrub`. (`engine.stderr.log` is raw early output, and is scrubbed only when bundled.)
- `engine.log` and `app.log` are never larger than 10 MiB plus one event, and no more than six files exist per log. `engine.stderr.log` is capped only at each engine spawn.
- A bundle never contains a file from outside the logs dir except the three it generates.
- `README.txt` and `system.json` are in every saved bundle.
- A staged bundle never touches disk until **Save…**, and then only at the chosen path (via its `.partial`).
- Detailed logging is never on at engine start, and is never persisted.
- Run output logs are never scrubbed, rotated or included.

### Security model

- The engine's new methods are answered for any peer the socket accepts (the same user, spec 0001). `diagnostics.snapshot` returns nothing secret by construction, and is scrubbed again when bundled. `log.set_detailed` changes only the level, and debug lines follow the same never log list.
- The webview gets bundle contents only as redacted text pages through `diagnostics_read`. It never gets a file path to read, and no file system, shell or HTTP permission (spec 0001's capability rule holds). The host reads only the fixed set of log file names in the logs dir.
- `diagnostics_reveal` takes only a path this session saved. Any other path gets `reveal_failed`.
- Bundles are `0600`. Log files are `0600` in a `0700` dir.
- No compliance scope. The data is the user's own, stays on their Mac, and is shared only by their hand.

### Configuration required

- `SWITCHYARD_LOG`: already exists. It sets the start filter (any `EnvFilter` directive) for the engine and the host. Unchanged in meaning, now also read by the host.
- No new settings, env vars or credentials.

### Critical test scenarios

- Happy path, over the real socket: with a devtools engine, run a fake agent, then call `diagnostics.snapshot`. It returns the versions, storage `ok`, agents, counts and settings. Verifies **AC-19**.
- Leak, marker based: start the engine with `SY_TEST_TOKEN=<marker A>` in its environment (the test login env) and a fake run whose prompt and output contain `<marker B>`. Make a store error happen, and stop the run. Then `assert_no_marker` for both markers over every file in the test logs dir. Verifies **AC-5**, **AC-6**.
- Scrubber end to end: `dev.log { level: "warn", message: "using ghp_<36 chars> and https://u:p@host" }`. `engine.log` has `[redacted:github_token]` and `https://[redacted:url_userinfo]@host`. Verifies **AC-6**.
- Scrubber units: each pattern masks its example and leaves a near miss alone. `risk-assessment-for-payments-2026`, `max_tokens=4096`, `GIT_AUTHOR_NAME=x` and `ssh://git@github.com` stay unmasked. `GITHUB_TOKEN=ghp_<36>` is masked once and counted once. `"password": "x"` and `--api-key=x` are masked. A stray `-----BEGIN PRIVATE KEY-----` masks at most 8 KiB after it. A registered 8 byte value is masked, a 7 byte one is ignored. A 40 KiB event is cut to 16384 bytes plus the marker on a UTF-8 boundary. Verifies **AC-6**, **AC-20**.
- Rotation: a `RotatingFile` with a small test limit, written past it eight times, leaves exactly `log`, `.1` to `.5`. A second writer that can't get the lock appends without rotating. A writer whose path was already rotated by another reopens it instead of rotating again. A file over the limit at open rotates first. Starting a second engine while one runs leaves the first engine's `engine.log` untouched (no rotation, no lines). Verifies **AC-2**.
- Fatal start: an engine that fails after the lock (a bad data dir) has an `ERROR` `engine failed` line with the chain in `engine.log`. Verifies **AC-7**.
- Format: a captured line matches `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z +(ERROR|WARN|INFO|DEBUG|TRACE) ` with no ANSI escape, an existing `0644` log file is `0600` after open, and an `rpc` span line carries `connection_id`, `request_id` and `method`. Verifies **AC-1**, **AC-8**.
- Error chain: an error with two sources logs `err=outer: middle: inner`. Verifies **AC-7**.
- Detailed toggle: `log.set_detailed { on: true }` makes a later client connect write a debug line, `engine.info.log_detailed` is true, and after an engine restart it is false and debug lines stop. Verifies **AC-3**, **AC-4**.
- Bundle builder (host unit tests over a temp logs dir): with 30 MiB of logs, `logs/` totals at most 20 MiB, the newest file is whole, the cut file starts with `[earlier lines left out]`, and the older ones show in `left_out`. The home path, username and hostname planted in a log come out as `~`, `<user>` and `<host>`. A `ghp_` token planted in an old, unscrubbed log comes out masked. Verifies **AC-11**, **AC-13**, **AC-14**.
- Engine down: with no engine connected, prepare returns `engine.included = false, reason = "not running"`, there's no `engine.json`, and the README states the reason. With a snapshot that hangs, the reason is `timed out after 3 s` within 4 s. Verifies **AC-12**, **AC-17**.
- Save: excluding `logs/app.log` leaves it out of the zip and lists it in README. Excluding `system.json` gives `fixed_excluded`. A target in a read only dir gives `write_failed` with no `.partial` left, and the staged bundle can still be read. A cancelled dialog returns `saved: null` and writes nothing. The zip and its entries open with `unzip -l`, and the file is `0600`. Verifies **AC-15**, **AC-16**, **AC-17**.
- Expiry: after 30 minutes untouched (with an injected clock), `diagnostics_read` gives `stale`. A second prepare makes the first id `stale`. Verifies **AC-18**.
- UI units (Vitest): `log.error` calls `log_ui` with the cut message. 25 calls in one window pass only 20 (host side counter test in Rust). The dialog traps focus, Escape closes it and returns focus, the checkboxes for README and system are disabled, and **Show more** loads the next page. axe finds no violations. Verifies **AC-9**, **AC-15**.
- Playwright through `sy-devbridge`: open the export dialog from Home's `stopped` state, see the file list, open `logs/engine.log`, and cancel. Verifies **AC-10**, **AC-15**.
- Lint: a scratch `println!` in `sy-core` fails clippy, and a scratch `console.log` in a screen fails ESLint (checked once by hand, kept as a CI property). Verifies **AC-20**.

## Build plan

Ordered as Tracer Bullets: first one thin line from a log call to a saved zip, then each segment thickened.

1. **`sy-log` thread through every binary.** Create `crates/sy-log` (default features plus `init`), with `init`, the UTC format, `RotatingFile` with the lock, `ScrubWriter` with just the `github_token` pattern, and `testing::assert_no_marker`. Swap both `logging.rs` files and `sy-devbridge`'s inline setup to it. Move the engine's file sink after the lock, and hold the guard in `main`. Wiring:
   - Workspace dependencies: `sy-log`, `zip` (deflate only), `regex`, `aho-corasick`, the `time` feature of `tracing-subscriber`, and the rustix `fs` and `system` features for `src-tauri`.
   - Spec 0001 amendment notes: the crate table row for `sy-log`; `sy-core`, `sy-infra`, `sy-daemon`, `src-tauri` and `sy-devbridge` may depend on it; `src-tauri` may also use `zip`; and the `cfg(unix)` allowance for `sy-log` file modes.
   - Mirror those rules in `scripts/check-boundaries.mjs`: the allow lists, and `sy-log` in the cfg allowed list.
   - Rotate `engine.stderr.log` in the launcher.

   Satisfies **AC-1**, **AC-2**, **AC-6** (partly), **AC-7** (partly).
2. **Thinnest export.** In the host: the Help menu with **Export Diagnostics…**, the `diagnostics:open` event and `diagnostics_take_request`, `diagnostics_prepare` (on `spawn_blocking`; logs only, no budget, plus a minimal README), the staged bundle mutex, each new command in `build.rs` and the capability, and `diagnostics_save` (save dialog, `.partial` then rename, `0600`, deflate via `zip`). In the UI: a bare dialog with the list and **Save…**. Satisfies **AC-10**, **AC-11** (partly), **AC-16**, **AC-18**.
3. **Full redaction.** All patterns in order, the secret registry and its login env registration, `Redacted<T>` on the login env and Keychain values, and the 16 KiB cap. The identity masker and pattern pass in the bundle builder. `dev.log`. The leak and scrubber tests. Satisfies **AC-5**, **AC-6**, **AC-14**.
4. **Bundle contents.** `diagnostics.snapshot` with `Store::diagnostics_counts()`, `system.json`, the 3 s timeout and the engine down reasons, the 20 MiB budget, and the full README with mask counts. Satisfies **AC-11**, **AC-12**, **AC-13**, **AC-17**, **AC-19**.
5. **Preview and accessibility.** `diagnostics_read` pages, the viewer with **Show more**, checkboxes and `exclude`, the masking note, focus trap, Escape, focus return, strings in `strings.ts`, the button on Home's `stopped` and `failed` states, the saved state with **Show in Finder** (`diagnostics_reveal`), and expiry and `diagnostics_discard`. Satisfies **AC-10**, **AC-15**, **AC-16**, **AC-18**.
6. **Detailed logging.** The reload handle, `log.set_detailed`, `engine.info.log_detailed`, the `CheckMenuItem`, `log_set_detailed`, and the sync on a new engine pid. Satisfies **AC-3**, **AC-4**.
7. **UI logs.** `log.ts`, the global handlers, `log_ui` with the cuts and the rate window, and ESLint `no-console`. Satisfies **AC-9**, **AC-20**.
8. **Convention migration.** The `rpc` and `run` spans; rename every field to the canonical names; `err = %sy_log::chain(&e)` everywhere; recheck each line's level against the policy; add clippy `disallowed-macros` with the listed exceptions. Satisfies **AC-7**, **AC-8**, **AC-20**.

## Consequences

**Positive**:
- One place decides how every process logs, so a fix to redaction or format lands everywhere at once.
- A secret has to get past three things to leak: the type, the rule, and the scrubber.
- A crash leaves a bundle you can still export, because the host builds it from files.
- Logs can't fill the disk: about 60 MiB per log at most.
- Every error carries its whole chain and its ids, so a bundle usually answers "why" without a repro.

**Negative / tradeoffs**:
- Every log event pays for a `RegexSet` scan. That's cheap for a clean line, but it isn't free on a hot path, so `trace` lines stay off by default for that reason too.
- Pattern scrubbing has false positives (a long `sk-` identifier in a commit message gets masked) and false negatives (a secret with no known shape and not registered). The registry and the rule cover the second. The first costs only readability.
- Repo paths and branch names stay in bundles by design. Someone with a private repo name has to untick or accept it, and the dialog's note says so.
- A second host process (rare, since macOS keeps the app single instance) may keep writing into a file that another process just turned into `.1`, until its next 1 MiB check reopens the path. Those lines are out of order, never lost. A second engine never opens `engine.log` at all.
- `engine.stderr.log` holds raw early output. It isn't scrubbed on disk (only in the bundle), and while one engine lives it can grow without a cap.
- The bundle masks only exact registered values and their `Debug` form. A secret that was URL encoded or base64 encoded, and has no known shape, still gets through.
- The username mask over masks a user named after a common word (`dev`, `admin`), and misses a 2 character name outside the home path.
- The migration touches about 90 call sites across most crates in one go, a broad diff to review.
- Lossy non blocking writes can drop lines under extreme bursts instead of slowing a run. That's the right trade for an agent runner, but a bundle may have a gap.
- Host menu labels are Rust strings, as the tray's already are, not in the UI's `strings.ts`.

**Neutral**:
- Spec 0001's crate table gains `sy-log`, and its `cfg(unix)` rule allows `sy-log` for file mode bits only.
- Spec 0002's "run logs only by opt in per run" for diagnostics becomes "never": run logs are not in bundles at all.
- `zip` is a new dependency (MIT, deflate feature only); it passes `deny.toml`'s licence list. `regex` was already in the tree.
- Old, unrotated `engine.log` and `app.log` files rotate on first start, and their content is scrubbed only when it goes into a bundle.

## Follow-up

- [ ] `/sync`: add `sy-log` and its conventions (canonical fields, `chain`, `Redacted`, the never log list, the clippy exceptions) to `crates/AGENTS.md`, and `log.ts` and `no-console` to `apps/desktop/AGENTS.md`.
- [ ] `/sync`: record in root `AGENTS.md` `Declined:` that no Agent Skill or MCP server was wanted for the `zip` crate.
- [ ] Feature 14 (project env vars): register every Keychain value it reads with `sy_log::secrets()`, and keep env var values `Redacted`.
- [ ] Feature 7 (design system): move the host menu and tray labels into the string catalog, add command palette entries for Export Diagnostics and Detailed Logging, and restyle the export dialog with the design system.
- [ ] Spec 0002: mark its "diagnostics bundle may include run logs by opt in per run" line as changed by this spec.
- [ ] Once real bugs come in, review which scrubber kinds fire and whether a pattern needs adding or tightening.
