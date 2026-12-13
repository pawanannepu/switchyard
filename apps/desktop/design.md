# switchyard design system

Specs: [0033](../../docs/specs/0033-interface-redesign.md) (how it looks and behaves), [0006](../../docs/specs/0006-design-system-ui-foundation.md) (tokens, primitives, catalog). Code: `src/ui/`.

The one idea: **color means status**. Surfaces, text and buttons are neutral, so an agent that needs you is the loudest thing on the screen.

## Tokens (`src/ui/tokens.css`)

Every color, size, space, radius, shadow and duration is a `--sy-*` variable, and raw values live only there. `tokens.test.ts` fails on a raw color elsewhere, and on a pair of colors with too little contrast in either theme.

- **Surfaces**: `--sy-sidebar`, `--sy-bg`, `--sy-surface`, `--sy-surface-raised`, `--sy-surface-sunken`, `--sy-control`; on top of any of them `--sy-surface-hover`, `-pressed`, `-selected`
- **Text**: `--sy-text` (body), `--sy-text-muted` (secondary), `--sy-text-faint` (hints). All three pass AA.
- **Lines**: `--sy-border-soft`, `--sy-border` (dividers), `--sy-border-strong` (edges of fields, 3:1); `--sy-hairline` is the thinnest line a screen can draw
- **Main button**: `--sy-ink`, `--sy-ink-hover`, `--sy-on-ink`
- **Blue**: `--sy-accent`, `--sy-accent-text`, `--sy-accent-bg`, `--sy-focus`, for focus, links, switches and what is new
- **Danger**: `--sy-danger`, `--sy-danger-text`, `--sy-on-danger`
- **Status**: `--sy-status-{running,waiting,finished,failed,queued,merged}` is text, `--sy-status-{waiting,failed}-bg` a tint, `--sy-mark-*` the sign
- **Terminal**: `--sy-terminal-*` and `--sy-ansi-*`, dark in both themes
- **Type**: system stack; `--sy-text-xs` 11 · `sm` 12 · `md` 13 (body) · `lg` 15 · `xl` 17; weights `--sy-weight-medium`, `--sy-weight-bold`
- **Space**: `--sy-space-1..8` = 4, 8, 12, 16, 20, 24, 32, 40
- **Radius**: `md` 6 · `lg` 10 · `xl` 14 · `pill`
- **Heights**: controls 28, small 24, large 34; toolbar 52
- **Motion**: `--sy-dur-press` 100 ms · `fast` 120 · `--sy-dur` 180 · `slow` 260, all 0 under reduced motion; `--sy-ease-out` for what appears

Themes: `data-theme="light" | "dark"` on `<html>`, from the `ui.theme` setting (`system` follows the Mac). `prefers-contrast: more` has stronger text and lines.

## Components (`src/ui/`)

| File | Has |
|---|---|
| `controls.tsx` | `Button` (default, primary, danger, ghost; sm, md, lg), `IconButton` (label required), `TextField`, `TextArea`, `Select`, `Checkbox`, `Switch` |
| `Combobox.tsx` | A field with a filterable list that also takes your own text |
| `Dialog.tsx` | `Dialog` (native `<dialog>`; gives the focus back, `returnFocus` when the opener is gone), `confirm()` with `ConfirmHost` |
| `status.tsx` | `StatusMark` (the sign), `StatusBadge` (sign and name), `statusTone` |
| `menu.tsx` | `MenuButton`, `contextMenu`: the same items open from a button and a right click |
| `widgets.tsx` | `Tabs`, `TabPanel`, `Segmented`, `Banner`, `EmptyState`, `Spinner`, `Kbd`, `AgentTile`, `Badge`, `Progress`, `Changes` (lines added and removed) |
| `settings.tsx` | `SettingsPage` with its index, `SettingsGroup`, `SettingRow` |
| `SplitPane.tsx` | Two panes with a divider you can drag or move with the arrow keys |
| `toasts.tsx` | `toast()` with `Toasts` |
| `time.tsx` | `Age`, `Elapsed`: times that keep themselves current |
| `Logo.tsx` | `Logo`: the mark and the name, in the text's color |
| `commands.tsx`, `keymap.ts` | `useCommands` (palette, menu bar and keys in one), `useShortcuts` |
| `roving.ts` | `useRoving`: arrow keys, Home, End and typeahead in a list |

Every screen starts with a `Toolbar` (`src/shell/Toolbar.tsx`), which is also the window's title bar: title, one line of detail, and its actions at the right.

## The logo

Two parallel tracks and a route that switches between them, which together read as an S. Drawings: `src-tauri/icons/source/`.

- `icon.svg`: the app icon, on Apple's 1024 grid. `icon-small.svg`: the same with thicker tracks on whole pixels, for 16 and 32 px.
- `tray.svg`: black on clear, for the menu bar, where macOS picks the color. `mark.svg`: the mark alone.
- Red (`#e5161f`) is for the app icon and the website only. In the app the mark is one color, because color means status.

## Rules

- Status is never color alone: its sign has a shape of its own, and its name stands beside it or in its label.
- One main button (`variant="primary"`) per screen or dialog.
- What you do with the keyboard never animates. Press feedback, what opens under the pointer and what arrives by itself do, with transitions and `@starting-style`, never keyframes you can't interrupt.
- A request is answered only where all of it can be read.
- Every control has an accessible name; icon only buttons use `IconButton` with `label`.
- The focus ring is 2 px `--sy-focus`, for the keyboard only. Dialogs give the focus back to what opened them.
- Every action is a command (`useCommands`) with one name everywhere. Keys without ⌘ never act while you type.
- Every string comes from `strings` (`src/i18n/en/`), with `plural()` and the `format*` helpers for numbers, sizes, dates and durations.
- Destructive actions go through `confirm({ danger: true })`.
- What an agent says is rendered as text, never as HTML.
- `color-mix()` and regex lookbehind are missing from WebKit on macOS 13.0 and 13.1. Don't use them.
