# 0006. Design system and UI foundation: tokens, in house accessible primitives, a command palette and a typed string catalog

**Date**: 2026-12-12
**Status**: In Progress

## Summary

This spec sets how switchyard looks and how its UI is built. Colors, type and spacing live in one set of design tokens (named CSS variables) with a dark and a light theme. The base components (buttons, fields, dialogs, lists, tabs, menus, toasts) are written in house on top of native HTML elements, so keyboard use and screen readers work the same everywhere without a heavy component library. A command palette (Cmd K) reaches every action, and every UI string sits in one typed catalog, ready for translation.

Decided in one pass without a design conversation: every choice below is the recommended option, marked **Assumed** where you may want to revisit it.

**Spec 0033 redesigned how it looks**: the token values, the status signs and names (its AC-2), the shell (AC-9 here: the engine's state moved from the status bar into the sidebar, and the smallest window is 760 x 480), and which motion there is. The rules below on tokens, primitives, the palette, the keymap and the catalog still hold. `apps/desktop/design.md` lists what exists now.

## Requirements

**User stories**:
- As a switchyard user, I want a calm, consistent interface in dark or light, so I can leave it open all day.
- As a keyboard user, I want every action reachable from the keyboard and a command palette, so I never need the mouse.
- As a screen reader user, I want every control labelled and every status change announced.
- As a translator, I want every UI string in one catalog with typed plural and format helpers.

**Acceptance criteria**:
- **AC-1**: All colors, type sizes, spacing, radii, shadows and motion durations come from tokens in `src/ui/tokens.css`. Component CSS uses only `var(--sy-*)` values (no raw hex outside `tokens.css`).
- **AC-2**: Two themes, light and dark. The theme follows the system by default; `ui.theme` (`system` | `light` | `dark`) overrides it, is stored in the engine's global `setting` table through `setting.set`, and is mirrored to `localStorage` so the first paint has the right theme.
- **AC-3**: Every text and icon token pair used for text meets WCAG 2.2 AA contrast (4.5:1 body text, 3:1 large text and UI component boundaries) in both themes. Status colors are never the only signal: each status also has an icon shape and a text label.
- **AC-4**: Every interactive element shows a visible focus ring (`--sy-focus`, 2px, offset 2px) and has an accessible name. Focus is never lost: dialogs trap focus, restore it to their opener on close, and close on Escape.
- **AC-5**: Base components exist in `src/ui/`: `Button`, `IconButton`, `TextField`, `TextArea`, `Select`, `Checkbox`, `Switch`, `Dialog`, `ConfirmDialog`, `Tabs`, `Listbox` (roving focus, typeahead), `Menu`, `Toasts` (polite live region), `StatusBadge`, `Kbd`, `EmptyState`, `Spinner`, `Banner`, `SplitPane`.
- **AC-6**: A command palette opens with Cmd K (and Cmd Shift P), lists every registered command with its shortcut, filters by fuzzy match, and runs the chosen command with Enter. It follows the ARIA 1.2 combobox plus listbox pattern. Features register commands with `useCommands`.
- **AC-7**: Global shortcuts are registered in one keymap (`src/ui/keymap.ts`). `?` (outside a text field) opens a shortcuts dialog listing them. No shortcut fires while focus is in a text field unless it uses Cmd.
- **AC-8**: Every UI string lives in the catalog (`src/i18n/en.ts`, typed by `Catalog`). Plurals use `Intl.PluralRules`, numbers, bytes, dates and durations use `Intl` helpers in `src/i18n/format.ts`. `strings` stays the import every component uses.
- **AC-9**: The app shell has a sidebar (projects and navigation), a main area, and a status bar (engine connection, running and queued counts). Layout reflows down to a 900 x 600 window without horizontal scroll.
- **AC-10**: Motion respects `prefers-reduced-motion` (every transition token drops to 0ms).
- **AC-11**: `setting.get { key }` and `setting.set { key, value }` exist on the engine for the allowed UI and app keys (`ui.*`, `notifications.*`, `limits.*`, `storage.log_cap_bytes`, `editor.*`, `updates.*`). Any other key returns `InvalidParams`. `setting.set` journals `setting_changed` and broadcasts `setting.changed`.
- **AC-12**: `apps/desktop/design.md` lists the tokens, the components and the rules above, briefly.

## Decision

**Chosen option**: Option 1: CSS custom property tokens with plain co located CSS, in house primitives on native elements, a typed TS string catalog.

- **Styling** (Assumed): design tokens as CSS custom properties, one CSS file per component imported by the component, class prefix `sy-`. Runner up: vanilla-extract (typed tokens, but a build plugin and more moving parts).
- **Primitives** (Assumed): in house, on native `<dialog>`, `<button>`, `<input>`, `<select>`, with roving tabindex for lists. Runner up: React Aria Components (excellent accessibility, a large dependency whose styling model fights plain CSS).
- **Theme persistence** (Assumed): the engine's global `setting` table, so a future CLI or second window agrees, plus a `localStorage` mirror for first paint.
- **Catalog** (Assumed): a typed TS object per locale. Runner up: ICU message files with a runtime (more tooling, no gain until a second language).
- **Icons**: inline SVG components in `src/ui/icons.tsx`, 16 and 20 px, `aria-hidden` unless standalone.
- **Typeface**: the system stack (SF Pro on macOS), `ui-monospace` (SF Mono) for code and terminals.

**Implementation skills**: `vercel-react-best-practices`, `zustand`, `typescript-pro`, `accessibility-engineering` (all under `.claude/skills/`).

## Rationale

The app is a dense, long lived tool. Native elements give the most reliable keyboard and screen reader behaviour in WebKit with the least code, and plain CSS with tokens keeps Vite's build untouched. The engine already owns all persistent state, so the theme belongs there too.

## Feature design

**Tokens** (both themes): neutral ramp `--sy-gray-0..12`, surfaces `--sy-bg`, `--sy-surface`, `--sy-surface-raised`, `--sy-surface-sunken`, text `--sy-text`, `--sy-text-muted`, `--sy-text-faint`, borders `--sy-border`, `--sy-border-strong`, accent `--sy-accent`, `--sy-accent-text`, `--sy-on-accent`, status `--sy-status-{running,waiting,finished,failed,queued,stopped,idle}` each with a `-bg` pair, `--sy-danger`, `--sy-focus`. Type scale `--sy-text-xs` 11px, `sm` 12px, `md` 13px (body), `lg` 15px, `xl` 18px, `2xl` 22px; weights 400, 500, 600. Spacing `--sy-space-1..8` (4, 8, 12, 16, 20, 24, 32, 40 px). Radii `--sy-radius-sm` 4, `md` 6, `lg` 10. Motion `--sy-dur-fast` 100ms, `--sy-dur` 160ms.

**Status vocabulary** (shared by board, workspace, inbox): `queued`, `preparing`, `starting`, `running`, `waiting_input`, `finished`, `failed`, `stopped`, `lost`, `idle`, `merged`, `discarded`, each with a label, a color token and an icon.

**API surface**:
| Method | Kind | Inputs | Outputs | Errors |
|---|---|---|---|---|
| `setting.get` | request | `key` | `{ key, value? }` | `InvalidParams` |
| `setting.set` | request | `key`, `value` (JSON) | `{ key, value }` | `InvalidParams`, `StorageUnavailable` |
| `setting.changed` | notification | | `{ key, value }` | |

**Value sourcing**: theme comes from `setting ui.theme`, else `localStorage`, else `system`. Command list comes from the `useCommands` registry. Shortcut labels come from the keymap.

**Security model**: settings are local, single user. Only allowlisted keys are writable, so a client can't touch `storage.probe` or internal keys.

## Build plan

1. Tokens, themes, base element styles, reduced motion; theme boot script. Satisfies **AC-1**, **AC-2**, **AC-3**, **AC-10**.
2. `setting.get`, `setting.set`, `setting.changed` in protocol, core allowlist, daemon; regenerate TS. Satisfies **AC-11**.
3. Catalog move to `src/i18n/`, format helpers. Satisfies **AC-8**.
4. Primitives in `src/ui/`. Satisfies **AC-4**, **AC-5**.
5. Keymap, command palette, shortcuts dialog. Satisfies **AC-6**, **AC-7**.
6. App shell (sidebar, main, status bar) and restyle of Home and diagnostics. Satisfies **AC-9**.
7. `design.md`. Satisfies **AC-12**.

## Consequences

**Positive**: one look everywhere, no component library to upgrade, keyboard first by construction.
**Negative**: in house primitives are code you own; complex widgets (a combobox) need care.
**Neutral**: `strings.ts` re exports the catalog so existing imports keep working.
