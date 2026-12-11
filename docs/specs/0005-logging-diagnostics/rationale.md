# 0005. Logging and diagnostics: rationale

The decision record for [index.md](index.md). `/develop` builds from the index; this file explains why.

## Context

switchyard runs many AI coding agents at once in three processes: the `switchyardd` engine, the Tauri app host, and the React UI in its webview. When something goes wrong, the logs on the user's Mac are almost the only evidence. There is no telemetry by product decision, and there won't be. A bug report is only as good as what the user can find, read and is willing to share.

These logs sit next to very sensitive data. Agents run with the user's login environment, which often holds API keys and tokens. Prompts can describe private work. Agent output can echo anything, including secrets an agent printed. Project env vars (feature 14) will put Keychain secrets into the processes the engine starts. Specs 0002 and 0004 already promised that store and supervisor logs carry no env values, arguments or prompts. But nothing enforces that beyond two tests, and the scope's "secrets never appear in logs or diagnostics" applies to every line any process writes.

Today each binary sets up `tracing` on its own (two `logging.rs` files and an inline setup in the dev bridge). They share no rotation and no redaction, and their timestamps differ. About 90 call sites mix field names (`run` and `run_id`, `connection` with no `_id`), and most errors are logged with only their top message, so the cause chain is lost. Logs grow without bound. The engine is a long lived daemon, so a debug session or a chatty failure can fill a disk.

The diagnostics need has a sharp edge: the moment a user most needs a bundle is often right after the engine crashed. Whatever collects diagnostics can't depend on the engine. And a user shown an opaque archive won't share it. They need to see what's inside, in a form they can read, before they hand it over.

Deciding this now is cheap: about 90 call sites, two sinks, and no shipped users. Every later feature adds log lines, and every one written before a convention exists has to be found and fixed later.

**Current state sampled** (from `crates/` and `apps/desktop/src-tauri`):

| Pattern | Example | Count (approx.) |
|---|---|---|
| Error as top message only | `tracing::warn!(%err, "could not prune old backups")` | 59 `err` fields |
| Short id field names | `tracing::warn!(%run, %err, "...")`, `connection = id` | 11 `run`, 4 `connection`, 3 `task`, 1 `project` |
| Error formatted into the message | `tracing::error!("engine failed: {err:#}")` | 1 |
| `_id` names (the target) | `agent_id = %p.agent_id` | 1 |
| Unbounded sinks | `tracing_appender::rolling::never(logs_dir, "engine.log")` | 2 |

## Options considered

### Option 1: a shared `sy-log` crate, layered redaction, a full migration, and a bundle built by the host

One crate gives every Rust binary the same pipeline: UTC text format, size rotation, and a scrubber on every sink. Secrets are kept out three ways: a `Redacted<T>` type, a "never log" rule backed by marker leak tests, and a pattern plus registry scrubber as the last line. Every existing call site moves to the canonical fields and full error chains in this feature. The app host builds the diagnostics bundle from the log files and adds an engine snapshot when the engine answers. You preview the redacted contents in a modal and save a zip yourself.

**Pros**:
- One implementation of format, rotation and redaction, so the three processes can't drift.
- Layered defences: a slip in one layer is caught by the next.
- The bundle works after an engine crash, through the same code path.
- The convention is uniform from day one, and new code copies a consistent codebase.

**Cons**:
- One more crate, and amendments to spec 0001's crate and `cfg` tables.
- A broad migration diff now.
- A scrubber cost on every event, plus false positive masks.

### Option 2: keep per binary setup, prevention only, enforce going forward, engine built bundle

Each binary keeps its own `logging.rs`, adding rotation to each. Secrets are kept out only by types, rules and tests, with no scrubber. The standard applies to new code, and old lines change when touched. The engine builds the bundle, since it owns the data. The host has a second, reduced builder for when the engine is down.

**Pros**:
- No new crate, no runtime scrubbing cost, and no false positive masks.
- The smallest diff now.
- The engine can include richer state directly.

**Cons**:
- One careless `?struct` or a third party error message carrying a token leaks straight to disk, with nothing behind it.
- Two bundle builders, and the one you need after a crash is the one less used and less tested.
- Two or three logging setups that can drift. Mixed field names linger for months.

### Option 3: macOS unified logging (`os_log`) as the sink, `log collect` for diagnostics

Route `tracing` into Apple's unified logging system (through an `os_log` layer). Use its privacy markers so values print as `<private>` unless a profile is installed, and export with `log collect --last 1h`, filtered by subsystem.

**Pros**:
- The OS handles rotation, retention and storage, with near zero write cost.
- Built in privacy redaction, and Console.app for live viewing.
- A standard format Apple tooling understands.

**Cons**:
- macOS only. The core is meant to stay cross platform, and Linux and Windows would need a second design.
- `tracing` fields don't map cleanly onto `os_log` privacy markers. A field is either all public or all private, and errors would be private and useless.
- `.logarchive` bundles can't be read without a Mac and `log show`. A user can't preview one in any useful way, and retention can't be controlled per app.
- An agent echoing a token into a log message is still public unless marked.

### Option 4: document the standard only

Write the convention and the never log list into `AGENTS.md`. Rely on review, and add a bundle that zips the logs dir as is.

**Pros**:
- Almost no code.
- No runtime cost.

**Cons**:
- The bundle would ship whatever is on disk, unmasked, including your username and any leaked secret.
- No enforcement: the guarantee lasts only until the first busy week.

## Rationale

The forces that decide this are sensitivity and failure timing. The logs live next to tokens, prompts and agent output, and the product promise is that secrets never appear in logs or diagnostics. Option 2 and Option 4 make that promise depend on every future line being written correctly, by every contributor and every agent working on the code. That's the failure mode that shows up in practice: a third party error's `Display` includes a URL with credentials, or a struct gets `Debug` printed with a token inside. The scrubber exists for exactly the line nobody thought about. Its cost (one `RegexSet` scan per event at info level, a handful of lines per run) is small next to the cost of one leaked key in a public GitHub issue. The registry closes the gap for secrets with no known shape, because the engine already knows which env vars and Keychain values it holds.

Building the bundle only in the host follows from when bundles are needed. The engine down case isn't an edge case for diagnostics; it's the main case. One builder that treats the engine snapshot as optional means the path used after a crash is the same, well tested path used every time. The host can already read the logs dir (it opens `engine.stderr.log` today) and already owns the save dialog. The webview gets only redacted text pages, so spec 0001's "no file system in the UI" rule holds.

Option 3 was the strongest alternative on operations, but it fails the user facing half of the feature. A `.logarchive` can't be previewed by the person deciding whether to share it, its privacy model is per field rather than per value, and it ties the logging story to macOS when the core is meant to stay portable. Plain text files we rotate ourselves are boring, readable in any editor or GitHub issue, and behave the same on every OS.

The full migration, rather than "new code only", is cheap now and expensive later. At about 90 call sites, one pass takes an afternoon. A codebase with two naming styles teaches every new contributor, and every coding agent, both. Text over JSON lines was chosen because the readers are people: you in the preview, and the maintainer in an issue. Structured `key=value` fields keep the lines greppable. Size based rotation (10 MiB x 5) over daily rotation was chosen because a daemon's worst day is unbounded under time based rotation, and disk bounds are a theme of spec 0002. The 20 MiB budget keeps a zipped bundle well under GitHub's 25 MB attachment limit. Masking user and host but not repo names balances privacy against debuggability. The dialog's note tells you what stays, so the choice is yours.

**Decisions made for you, and the runner up for each:**
- New crate `sy-log` over putting it in `sy-client`: `sy-client` is about the socket, and the host can't use `sy-core`. Runner up: `sy-client`.
- `Redacted<T>` lives in `sy-log` (default features, no subscriber), so `sy-core` can use it without pulling in the subscriber. Runner up: a copy of the type in `sy-core`, which the host couldn't use.
- `ScrubWriter` per event, rather than a `tracing` layer that rewrites field values: it catches secrets inside messages and third party `Display` output too, and the text is already formatted. Runner up: field visitor redaction, which misses message text.
- Lossy non blocking file writes: a run must never stall on logging (spec 0001's slow consumer rule). Runner up: blocking writes.
- Rotation guarded by `File::try_lock` (std, no `cfg`), plus a size recheck under the lock: it's safe for the rare second process without platform code. The engine also attaches its file sink only after it holds `engine.lock`, so a second engine never touches `engine.log`. Runner up: an inode check and reopen, which needs `cfg(unix)` logic.
- Scrubbing on the non blocking worker thread, not the caller's: a run's supervision path pays only for formatting. Runner up: scrubbing in the caller, which is simpler but puts regex work on hot paths.
- One pass with merged, non overlapping matches: a secret is masked and counted once, and masked text is never matched again. Runner up: one replace per pattern in sequence, which double counts and can match its own output.
- `aho-corasick` for the secret registry: it's built for many literals and already in the tree through `regex`. Runner up: one big `regex` alternation.
- Key patterns start at a word boundary, and `secret_assignment` skips counters: branch names and model settings stay readable. The cost is missing a key glued onto a word, which is rare in practice.
- The staged bundle is kept in memory (at most about 21 MiB, and the build reads newest first and stops at the budget, so the peak stays near that, not the 130 MiB on disk): no temp files to clean up or leak. Runner up: a staging dir in the data dir.
- 256 KiB viewer pages with **Show more**: you can see everything without putting 20 MiB into the DOM. Runner up: showing only the newest 1 MiB, which breaks "see what's in it".
- Masks as `[redacted:<kind>]`: the reader knows what kind of thing was there without seeing it. Runner up: a bare `[redacted]`.
- `rpc` and `run` spans at info level: warn and error lines inside them keep their ids at the default level. Runner up: debug spans, whose fields disappear at info.
- Detailed logging raises only switchyard's own targets to `debug`: third party debug output is noise and a bigger leak surface. Runner up: a global `debug`.
- The host syncs to the engine's `log_detailed` on each new engine pid: that gives "off at engine restart" for both processes with no stored state. Runner up: the host pushes its own state to a new engine, which breaks "turns off at restart".
- The `zip` crate with deflate only: macOS opens it with a double click, and GitHub accepts it. Runner up: `tar` plus `flate2`.
