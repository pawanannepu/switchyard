# 0031. User and contributor docs

**Date**: 2026-12-12
**Status**: In Progress

## Summary

Docs live in the repository as Markdown, next to the code they describe: a README that says what switchyard is and how to start, a user guide that covers install, a quickstart and every feature, and a contributor guide that covers the architecture, writing an adapter, testing with the fake agent and releasing.

## Requirements

- **AC-1**: `README.md`: what it is, the supported agents, install, a five line quickstart, links to the guides.
- **AC-2** (changed 2026-12-14: one page per task in `docs/guide/`, with `docs/user-guide.md` as their index): install (and the first run flow), quickstart, then a section per feature: projects and tasks, the board, workspaces (terminal, changes and review, scripts, activity, pull requests, usage), comparisons, approvals, notifications, the sandbox, environment and secrets, scripts, templates, MCP servers and plugins, agents managing workspaces, history, limits, resume, updates, keyboard shortcuts, privacy.
- **AC-3**: `docs/contributing.md`: the two process architecture and the crate rules, the dev loop and commands, writing an adapter (the contract, a decoder, registration, testing with the fake agent), the protocol and codegen, specs and scope, the release process.
- **AC-4**: Docs are updated as features ship (`/sync` flags stale ones).
- **AC-5** (added 2026-12-14): `apps/website` is a static website with a start page, a download page and the docs, built from the Markdown of AC-2 so nothing is written twice. Its build fails on a broken link, anchor or image, and runs with `pnpm test`. `.github/workflows/website.yml` deploys it to GitHub Pages from `main` and after a release is published.

## Build plan

1. README, user guide, contributor guide. (AC-1 to AC-3)
2. The website and its workflow. (AC-5)
