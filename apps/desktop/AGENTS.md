# @switchyard/desktop

## Overview

The switchyard app: a Tauri 2 window whose Rust host (`src-tauri/`) owns the window, the menu bar item, notifications and the engine launcher, and relays JSON-RPC frames to `switchyardd`. The React UI (`src/`) only renders and sends requests. Closing or crashing either one never stops an agent.

## Stack

- **Host**: Rust, Tauri 2.12 (`tray-icon`), `tauri-plugin-dialog`; depends only on `sy-protocol` and `sy-client`
- **UI**: React 19, TypeScript (strict), Vite 8, TanStack Router (memory history), Zustand 5, @xterm/xterm 6 with the WebGL addon

## Key files

| File | Owns |
|---|---|
| `src-tauri/src/engine.rs` | the host's one engine connection: find or start, hello, relay, connection state |
| `src-tauri/src/launcher.rs` | spawns `switchyardd` detached so it outlives the app |
| `src-tauri/src/tray.rs`, `quit.rs` | menu bar item; quit asks first when agents run |
| `src-tauri/src/menu.rs`, `window.rs` | the menu bar (the page says which commands it can run now); the window's remembered place |
| `src-tauri/capabilities/default.json` | the webview's only permissions: the host's own commands, and dragging and zooming its window |
| `src/engine/` | transport choice (Tauri channel or dev bridge), client, connection store |
| `src/terminal/` | one xterm.js terminal per run, and the `run.output` router |
| `src/router.tsx` | routes, memory history |
| `src/shell/` | sidebar, toolbar (also the title bar), menu bar state, what shows without an engine |
| `src/ui/` | the UI kit and its tokens; see [design.md](design.md) before you build a screen |
| `src/features/work/status.ts` | which board group a status belongs to; every count uses it |
| `src/i18n/en/` | every UI string (`src/strings.ts` re exports it) |

## Commands

```bash
pnpm dev                                    # builds the real engine, then tauri dev
pnpm dev:devtools                           # same with the fake agent and Load check, data in /tmp/sy-devtools
pnpm --filter @switchyard/desktop dev       # Vite only (use the dev bridge)
pnpm --filter @switchyard/desktop typecheck
pnpm --filter @switchyard/desktop test      # Vitest units in jsdom (src/**/*.test.tsx)
pnpm --filter @switchyard/desktop test:e2e  # Playwright in WebKit; e2e/global-setup.ts starts the engine and bridge
pnpm app:build                              # universal signed .app
```

## Conventions

- UI code is folder by feature under `src/features/<feature>/` (screens, components, store slice, tests together). `engine/`, `terminal/` and a shared `ui/` stay top level.
- The webview is untrusted: never add Tauri file system, shell, HTTP or process plugins or capabilities.
- The host has no business logic. It rewrites only the request `id` when relaying.
- Agent supplied text is rendered as text, never as HTML. Terminal bytes go straight to xterm.js, bypassing React.
- Zustand stores use narrow selectors so one status tick redraws one card.
- Every UI string goes in the catalog, `src/i18n/en/<area>.ts`.
- Every action is a command (`useCommands`), so the palette, the menus and the menu bar share its name and key. A command the menu bar offers also needs its id in `HostCommandId` (`sy-protocol`) and a row in `menu.rs`.
- WCAG 2.2 AA and keyboard first: every action reachable by keyboard, visible focus, labelled controls.

## Gotchas

- WebKit on macOS 13.0 and 13.1 has no `color-mix()` and no regex lookbehind. Tints are tokens in `src/ui/tokens.css`.
- The content reaches under the window's own buttons: a new screen starts with `Toolbar`, which leaves them room.
- Notifications and the menu bar only behave correctly in the built, signed `.app`, never in `tauri dev`.
- Tauri WebDriver doesn't work on macOS; Playwright drives the Vite build through `sy-devbridge` instead.
- A webview reload fails every in flight request; the UI must attach again rather than assume the stream continued.
- `tsconfig.json` is a files-less solution over `tsconfig.app.json` (the UI) and `tsconfig.node.json` (configs, e2e). Both keep `noEmit`, so neither can be `composite` or referenced from a project that has its own files.
- In WebKit on macOS (so in the app and in Playwright), plain Tab skips links; Option+Tab reaches them. Keep this in mind for keyboard first navigation and e2e tests.
- Vite loads `vite.config.js` before `vite.config.ts`, so a stray compiled copy silently replaces the real config. `tsconfig.node.json` sets `noEmit` so `tsc -b` never writes one; keep it that way.

## Agent skills

- [tauri](../../.claude/skills/tauri/): `full-stack-skills/tauri-skills`, index for Tauri framework work
- [tauri-ipc](../../.claude/skills/tauri-ipc/): `full-stack-skills/tauri-skills`, commands, channels and invoke between UI and host
- [tauri-security](../../.claude/skills/tauri-security/): `full-stack-skills/tauri-skills`, capabilities and permission scopes
- [tauri-build](../../.claude/skills/tauri-build/): `full-stack-skills/tauri-skills`, production builds and bundles
- [tauri-v2](../../.claude/skills/tauri-v2/): `pedronauck/skills`, Tauri v2 config and IPC patterns (spec 0001 wins on conflict)
- [vercel-react-best-practices](../../.claude/skills/vercel-react-best-practices/): `vercel-labs/agent-skills`, React performance patterns
- [tanstack-router](../../.claude/skills/tanstack-router/): `tanstack-skills/tanstack-skills`, type safe routes
- [zustand](../../.claude/skills/zustand/): `pedronauck/skills`, store organisation
- [vite](../../.claude/skills/vite/): `antfu/skills`, Vite config and plugins
- [distributing-tauri-for-macos](../../.claude/skills/distributing-tauri-for-macos/): `dchuk/claude-code-tauri-skills`, DMG, bundle, entitlements (feature 24)
- [macos-packaging-notarization](../../.claude/skills/macos-packaging-notarization/): `robinebers/skills`, signing and notarization (feature 24)
- [vitest](../../.claude/skills/vitest/): `antfu/skills`, UI unit tests
- [playwright-cli](../../.claude/skills/playwright-cli/): `microsoft/playwright-cli`, e2e tests against the Vite build via `sy-devbridge`
- [accessibility-engineering](../../.claude/skills/accessibility-engineering/): `addyosmani/agent-skills`, WCAG 2.2 AA practice

Declined: xterm-js (ssv445), signing-tauri-apps (dchuk)

## Related specs

- [0001 Stack & architecture](../../docs/specs/0001-stack-architecture/index.md)
- [0032 Agent activity, screens, approvals](../../docs/specs/0032-agent-activity-screens-approvals.md)
- [0033 Interface redesign](../../docs/specs/0033-interface-redesign.md)

_Drafted by /audit from the repo, worth a quick human pass. Edit freely: once a line stops matching this draft, later runs treat it as curated and will flag rather than overwrite it._
