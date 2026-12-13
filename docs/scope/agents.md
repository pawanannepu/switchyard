# Agents

Adapters, onboarding and extensions. Every adapter builds on the contract in [feature 4](foundations.md). Back to the [index](index.md).

## Slice 4: More agents

### 15. Codex adapter · in-progress
Run Codex tasks exactly like Claude Code ones, through the user's installed and signed in CLI.
**Done when:** Codex tasks run, stream and report all four statuses and approval requests; detection tells installed from signed in without reading any token; the adapter adds no core code.
spec [0014](../specs/0014-codex-gemini-opencode-adapters.md), [0032](../specs/0032-agent-activity-screens-approvals.md) · code in `crates/sy-adapters/codex/`
- [x] Design it (spec): `/architect codex adapter`
- [x] Build it: `/develop codex adapter`
  - [x] Launch with mode mapping, trust and per run hooks override (AC-1)
  - [x] Hooks decoder with held permission requests, detection with login status (AC-2, AC-3)
  - [x] Registered with no core change; outer sandbox skipped for Codex (AC-4)
- [ ] Verify it: `/check verify codex adapter` (skipped in the one pass build)
- [ ] Test it: `/test codex adapter` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review codex adapter`
- [ ] Document it: `/document codex adapter`

### 16. Gemini CLI adapter · in-progress
Run Gemini CLI tasks through the user's installed and signed in CLI.
**Done when:** Gemini CLI tasks run, stream and report all four statuses and approval requests; detection never reads a token; no core code changes.
spec [0014](../specs/0014-codex-gemini-opencode-adapters.md) · code in `crates/sy-adapters/gemini/`
- [x] Design it (spec): `/architect gemini cli adapter`
- [x] Build it: `/develop gemini cli adapter`
  - [x] Launch with approval mode and a system settings file of hooks (AC-1)
  - [x] Hooks decoder, typed approval answers, detection (AC-2, AC-3)
  - [x] Registered with no core change (AC-4)
- [ ] Verify it: `/check verify gemini cli adapter` (skipped in the one pass build)
- [ ] Test it: `/test gemini cli adapter` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review gemini cli adapter`
- [ ] Document it: `/document gemini cli adapter`

### 17. OpenCode adapter · in-progress
Run OpenCode tasks through the user's installed and signed in CLI.
**Done when:** OpenCode tasks run, stream and report all four statuses and approval requests; detection never reads a token; no core code changes.
spec [0014](../specs/0014-codex-gemini-opencode-adapters.md), [0032](../specs/0032-agent-activity-screens-approvals.md) · code in `crates/sy-adapters/opencode/`
- [x] Design it (spec): `/architect opencode adapter`
- [x] Build it: `/develop opencode adapter`
  - [x] Launch with permission rules through OPENCODE_CONFIG_CONTENT (AC-1)
  - [x] Pattern and quiet timer status, detected permission prompts (AC-2, AC-3)
  - [x] Registered with no core change (AC-4)
- [ ] Verify it: `/check verify opencode adapter` (skipped in the one pass build)
- [ ] Test it: `/test opencode adapter` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review opencode adapter`
- [ ] Document it: `/document opencode adapter`

### 18. Generic CLI adapter · in-progress
Add any command line agent through a small config, no code needed. Your own agent pk is the first proof.
**Done when:** you can add an agent by describing its command, arguments and how to tell its status; it runs, streams and reports status like a first class agent (with fewer details where the CLI gives less); pk runs this way; contributors can share configs.
spec [0015](../specs/0015-generic-cli-adapter.md), [0032](../specs/0032-agent-activity-screens-approvals.md) · code in `crates/sy-adapters/generic/`, `crates/sy-daemon/src/api/agents.rs`, `apps/desktop/src/features/agents/`, `docs/agents/`
- [x] Design it (spec): `/architect generic cli adapter`
- [x] Build it: `/develop generic cli adapter`
  - [x] Generic adapter crate: config, placeholders, prompt modes, pattern decoder (AC-1 to AC-3, AC-5)
  - [x] Migration 6, shared registry, agent.add, update, remove, config (AC-4)
  - [x] Agents screen editor and example configs including pk (AC-6)
- [ ] Verify it: `/check verify generic cli adapter` (skipped in the one pass build)
- [ ] Test it: `/test generic cli adapter` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review generic cli adapter`
- [ ] Document it: `/document generic cli adapter`

### 19. Agent detection & onboarding · in-progress
First launch finds your agents and gets you to a first running task in a couple of minutes.
**Done when:** first launch lists every supported agent as installed, signed in or missing (asking each CLI, never reading tokens), with a hint to fix missing ones; you add a first project and start a first task in about two minutes; you can rerun detection any time.
spec [0016](../specs/0016-agent-detection-onboarding.md), [0033](../specs/0033-interface-redesign.md) · code in `apps/desktop/src/features/agents/`, `crates/sy-daemon/src/api/mod.rs`
- [x] Design it (spec): `/architect agent detection & onboarding`
- [x] Build it: `/develop agent detection & onboarding`
  - [x] system.check and git version (AC-1)
  - [x] Welcome flow with skippable steps (AC-2)
  - [x] Agents screen with detection (AC-3, AC-4)
- [ ] Verify it: `/check verify agent detection & onboarding` (skipped in the one pass build)
- [ ] Test it: `/test agent detection & onboarding` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review agent detection & onboarding`
- [ ] Document it: `/document agent detection & onboarding`

## Slice 11: Extensions

### 32. MCP servers & agent plugins · in-progress
Configure MCP servers and agent plugins once per project, and pass them to each agent that supports them.
**Done when:** you can add, enable and disable MCP servers and plugins per project; each agent that supports them gets them through its official config; agents that don't are clearly marked; secrets in those configs use the secure storage from feature 14.
spec [0027](../specs/0027-mcp-servers-plugins.md) · code in `crates/sy-daemon/src/extensions.rs`, `crates/sy-adapters/*/src/lib.rs`, `apps/desktop/src/features/project/ExtensionsSection.tsx`
- [x] Design it (spec): `/architect mcp servers & agent plugins`
- [x] Build it: `/develop mcp servers & agent plugins`
  - [x] Migration 12, extension store and methods (AC-1 to AC-3)
  - [x] Launch options with resolved secrets, per adapter mapping (AC-4)
  - [x] Extensions section (AC-5)
- [ ] Verify it: `/check verify mcp servers & agent plugins` (skipped in the one pass build)
- [ ] Test it: `/test mcp servers & agent plugins` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review mcp servers & agent plugins`
- [ ] Document it: `/document mcp servers & agent plugins`

### 33. Agent managed workspaces · in-progress
A local control surface that lets an agent create, check on and close workspaces itself.
**Done when:** an agent can create a workspace, start a task, read its status and close it through a local interface; every agent made action obeys the same limits, sandbox and approvals as yours; nothing is exposed beyond your machine.
spec [0028](../specs/0028-agent-managed-workspaces.md) · code in `crates/sy-mcp/`, `crates/sy-daemon/src/api/agentctl.rs`, `crates/sy-daemon/src/dispatch.rs`, `crates/sy-adapter-api/src/lib.rs`
- [x] Design it (spec): `/architect agent managed workspaces`
- [x] Build it: `/develop agent managed workspaces`
  - [x] Migration 13, agent client kind and gate, agentctl methods with limits (AC-3, AC-4)
  - [x] sy-mcp server, bundled beside the engine (AC-2)
  - [x] Launch hooks add the server with per run token, settings switch, board mark (AC-1, AC-5)
- [ ] Verify it: `/check verify agent managed workspaces` (skipped in the one pass build)
- [ ] Test it: `/test agent managed workspaces` (skipped in the one pass build)
- [ ] Review it (fresh model): `/check review agent managed workspaces`
- [ ] Document it: `/document agent managed workspaces`

## Deferred
- **pk & Cursor agent first class adapters**: richer status and approvals than the generic adapter gives · needs a decision
