# Verify: Logging & diagnostics · spec 0005 · updated 2026-11-28
_Steps derived from spec 0005 acceptance criteria. `/check verify` runs these; `/test` locks the durable ones._

Most UI steps need the built, signed `.app` (the Help menu and native save dialog don't behave in `tauri dev`). Where a step says "the logs dir", that's `~/Library/Logs/dev.switchyard.app/`, or `<data dir>/logs` with `SWITCHYARD_DATA_DIR` set.

## UI / manual
- [ ] Launch the app, open `app.log` and `engine.log` → every line starts `YYYY-MM-DDTHH:MM:SS.mmmZ`, level right aligned to 5, no colour codes; an RPC line carries `rpc{connection_id=… request_id=… method="…"}:` → AC-1, AC-8
- [ ] `ls -l` the logs dir → `engine.log`, `app.log` and their `.lock` files are `-rw-------`; the dir is `drwx------` → AC-1
- [ ] Help menu → it holds **Detailed Logging** (unchecked) and **Export Diagnostics…** → AC-4, AC-10
- [ ] Tick **Detailed Logging** → the checkmark stays on; `engine.log` and `app.log` each get one `detailed logging on` info line, then `DEBUG` lines (client connected, `handled duration_ms=…`), never `TRACE` → AC-3, AC-4
- [ ] With it on, `pkill switchyardd`, let the app restart the engine → within a few seconds the checkmark clears and the engine logs no more `DEBUG` lines → AC-4
- [ ] With the app closed, `SWITCHYARD_LOG=sy_core=trace open -a switchyard`, tick Detailed Logging → `sy_core` still logs `TRACE` (never lowered) → AC-3
- [ ] Help > **Export Diagnostics…** while the window is hidden → the window shows and the dialog opens with a busy state, then the file list → AC-10
- [ ] Click **Export Diagnostics…** again while it's open → no second dialog, the open one is focused → AC-10
- [ ] In the dialog: `README.txt` and `system.json` checkboxes are ticked and disabled; the masking note is above the list → AC-15
- [ ] Tab through the dialog → focus never leaves it; Escape closes it and focus returns to what opened it → AC-15
- [ ] VoiceOver on the dialog → it's announced as a dialog by its title; each checkbox reads its path and size; the viewer reads as a read only text area → AC-15
- [ ] **View** `logs/engine.log` → its redacted text shows; on a log over 256 KiB a **Show more** button loads the next page until the end → AC-15
- [ ] Stop the engine (`pkill switchyardd`, then don't restart) → Home shows **Export diagnostics**; the dialog says `Engine facts left out: not running.`; there is no `engine.json` → AC-10, AC-12
- [ ] Untick `logs/app.log`, **Save…** → native dialog defaults to `~/Downloads/switchyard-diagnostics-<YYYYMMDDTHHMMSSZ>.zip`; type a name without `.zip` → saved with `.zip` added → AC-16
- [ ] Cancel the native save dialog → the export dialog stays open, nothing written → AC-16
- [ ] After a save → `Saved to <path>` with **Show in Finder**, which reveals the file → AC-16
- [ ] Save into a read only folder → an error with the reason shows, no `.partial` is left, and **Save…** still works for another folder → AC-16
- [ ] `unzip -l` the saved bundle → `README.txt`, `system.json`, (`engine.json` when connected), `logs/…`; never `runs/`, the database, backups or crash reports; `ls -l` shows `-rw-------` → AC-11, AC-16
- [ ] Open the saved `README.txt` → made time (UTC), app and engine versions, each file and size, mask counts per kind (including `home`, `user`, `host`, counts only), the files you left out, and the fixed "nothing was sent" paragraph → AC-17
- [ ] Leave the dialog open and untouched 30 minutes, then **View** a file → the "bundle expired" error → AC-18
- [ ] In devtools (Safari Web Inspector on the webview), run `Promise.reject(new Error("verify-0005"))` and `setTimeout(() => { throw new Error("verify-0005b") })` → `app.log` has two `ERROR ui:` lines with those messages and a `stack` field → AC-9

## Commands
- [ ] `cargo test --workspace --all-features` → all pass → AC-1 to AC-8, AC-11 to AC-14, AC-16 to AC-19
- [ ] `pnpm --filter @switchyard/desktop test` and `pnpm --filter @switchyard/desktop test:e2e` → all pass → AC-9, AC-10, AC-15
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `pnpm exec eslint .` → clean; a scratch `println!` in `sy-core` and a `console.log` in a screen each fail → AC-20
- [ ] `grep -rnE '(^|[(, ])[%?](err|e)[,)]|connection = |\brun = %|task = %|project = %' crates apps/desktop/src-tauri/src --include='*.rs'` → nothing → AC-7, AC-8
- [ ] Start an engine with `SY_TEST_TOKEN=verify-secret-0005` in its environment and `SWITCHYARD_LOGIN_ENV=inherit`, run a fake agent with that marker in its prompt, then `grep -r verify-secret-0005 <logs dir>` → no match → AC-5, AC-6
- [ ] Devtools engine: `dev.log { level: "warn", message: "ghp_<36 chars> https://u:p@host" }` → `engine.log` shows `[redacted:github_token]` and `https://[redacted:url_userinfo]@host` → AC-6
- [ ] Fill `engine.log` past 10 MiB (Detailed Logging plus a busy fake run, or a test limit) → it rotates to `engine.log.1`, at most `.5` kept; start a second `switchyardd` meanwhile → it prints `already running` on stderr and never touches `engine.log` → AC-2
- [ ] Make `engine.stderr.log` over 1 MiB, then let the app spawn the engine → it moves to `engine.stderr.log.1` → AC-2
- [ ] `diagnostics.snapshot` over the socket with storage broken (a corrupt `switchyard.db`) → answered, `storage.status` not `ok`, `counts` and `settings` `null`; `log.set_detailed` also answered → AC-19

## Value sourcing (one step per source)
- [ ] Line time: run with `TZ=Asia/Tokyo` → log times still end in `Z` and match UTC → AC-1
- [ ] Span fields: two clients calling at once → each line's `connection_id` matches its own connection, `request_id` its JSON-RPC id → AC-8
- [ ] Rotation size: append 9 MiB to `engine.log` by hand before starting the engine → it rotates once the engine's writes pass 10 MiB in total, counting the bytes already there → AC-2
- [ ] Engine detailed state: toggle via a second client (`log.set_detailed`) → the host's checkmark follows within one 3 s poll → AC-4
- [ ] Menu checkmark source: restart the engine with Detailed on → checkmark follows the new engine's `log_detailed` (off) → AC-4
- [ ] Start filter to restore: `SWITCHYARD_LOG=warn`, toggle Detailed on then off → back to `warn`, not `info` → AC-3
- [ ] `log_ui` level, message, stack: a 3000 byte `log.error` message arrives cut to 2048 bytes with ` [truncated 952 bytes]` → AC-9
- [ ] `log_ui` rate window: 25 UI errors in one burst → 20 lines, then on the next one after 10 s a `ui log lines dropped count=5` warn → AC-9
- [ ] Secret registry: a login shell variable `MY_API_KEY=verify-registry-0005` → after `env.refresh`, that value is `[redacted:secret]` wherever it's logged; `GIT_AUTHOR_NAME` and `SSH_AUTH_SOCK` values are not registered → AC-6
- [ ] Snapshot versions, pid, protocol, storage, login env → match `engine.info` at the same moment → AC-19
- [ ] Snapshot `started_at` and `uptime_ms` → `started_at` equals the end time of runs a restart marked `lost`; uptime grows between two calls → AC-19
- [ ] Snapshot `open_file_limit` → a number (4096 or the hard cap), `"unlimited"` only for no limit → AC-19
- [ ] Snapshot `agents` → identical to `agent.list`; no probe runs (no new `detection` lines) → AC-19
- [ ] Snapshot `counts` → archive one task: `tasks` drops by one, `archived_tasks` rises by one; `runs` has all 8 status keys → AC-19
- [ ] Snapshot `settings` → a global setting over 1024 bytes appears cut with the truncated marker → AC-19
- [ ] `system.json` → `app_version` matches About, `os_version`/`os_build` match `sw_vers`, `arch` is `aarch64` or `x86_64`, `data_dir_free_bytes` close to `df` → AC-11
- [ ] Identity sources → plant your home path in UPPER case, your username and `scutil --get ComputerName` in a log line → they come out `~`, `<user>`, `<host>`; a repo path under `~` keeps its tail → AC-14
- [ ] Expiry and rate clocks are monotonic → change the system clock by an hour while a bundle is staged → it neither expires early nor late → AC-18
- [ ] File order and budget → touch an older `engine.log.3` to be newest → it's taken first; with more than 20 MiB of logs the cut file starts `[earlier lines left out]` → AC-13
- [ ] Default save name → matches the prepare time in UTC, not local time → AC-16

## Acceptance-criteria coverage
- AC-1 UI 1, 2 · value 1 · `sy-log` format tests, `engine_log_lines_should_be_utc_millis…`
- AC-2 commands 7, 8 · value 3 · `RotatingFile` tests, `second_engine_should_exit_zero…`, launcher test
- AC-3 UI 4, 6 · value 6 · `detailed_filter` tests
- AC-4 UI 3, 4, 5 · value 4, 5 · `detailed_logging_should_apply_at_once…`
- AC-5 commands 5 · `login_env_secret_prompt_and_output…`, `capture_should_register_secret_named_values…`
- AC-6 commands 5, 6 · value 9 · scrubber unit tests, `dev_log_should_reach_engine_log_scrubbed`
- AC-7 commands 4 · `chain` tests, `engine_failing_after_the_lock…`
- AC-8 UI 1 · commands 4 · value 2
- AC-9 UI 21 · value 7, 8 · `log.test.ts`, host rate window test
- AC-10 UI 3, 7, 8, 13 · Playwright export test
- AC-11 UI 18 · value 16 · bundle builder tests
- AC-12 UI 13 · `engine_down_should_leave_out_engine_json…`
- AC-13 value 19 · budget test
- AC-14 value 17 · identity tests
- AC-15 UI 9 to 12 · `ExportDialog.test.tsx` (focus trap, Escape, axe), Playwright
- AC-16 UI 14 to 18 · value 20 · zip tests
- AC-17 UI 19 · README tests
- AC-18 UI 20 · value 18 · expiry tests
- AC-19 commands 9 · value 10 to 15 · `diagnostics_snapshot_should_report…`
- AC-20 commands 3
