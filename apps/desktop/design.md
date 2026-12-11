# switchyard design system

Spec: [0006](../../docs/specs/0006-design-system-ui-foundation.md). Code: `src/ui/`.

## Tokens (`src/ui/tokens.css`)

Every color, size, space, radius, shadow and duration is a `--sy-*` variable. Raw values live only in `tokens.css`.

- **Surfaces**: `--sy-bg`, `--sy-surface`, `--sy-surface-raised`, `--sy-surface-sunken`, `--sy-surface-hover`, `--sy-surface-selected`, `--sy-overlay`
- **Text**: `--sy-text` (body), `--sy-text-muted` (secondary, AA), `--sy-text-faint` (hints, AA)
- **Lines**: `--sy-border` (dividers), `--sy-border-strong` (control boundaries, 3:1)
- **Action**: `--sy-accent`, `--sy-on-accent`, `--sy-danger`, `--sy-on-danger`, `--sy-focus`
- **Status**: `--sy-status-{running,waiting,finished,failed,queued,merged}` plus `-bg`
- **Type**: system stack; `--sy-text-xs` 11 · `sm` 12 · `md` 13 (body) · `lg` 15 · `xl` 18 · `2xl` 22
- **Space**: `--sy-space-1..8` = 4, 8, 12, 16, 20, 24, 32, 40
- **Radius**: `sm` 4 · `md` 6 · `lg` 10 · `pill`
- **Motion**: `--sy-dur-fast` 100ms, `--sy-dur` 160ms, both 0 under reduced motion

Themes: `data-theme="light" | "dark"` on `<html>`, from the `ui.theme` setting (`system` follows the OS).

## Components (`src/ui/`)

`Button` (default, primary, danger, ghost; sm, md, lg) · `IconButton` (label required) · `TextField` · `TextArea` · `Select` · `Checkbox` · `Switch` · `Dialog` (native `<dialog>`) · `confirm()` with `ConfirmHost` · `Tabs` and `TabPanel` · `useRoving` (arrow keys, Home, End, typeahead) · `MenuButton` · `toast()` with `Toasts` · `StatusBadge` · `Kbd` · `EmptyState` · `Banner` · `Spinner` · `SplitPane` · `Icon.*`

## Rules

- Status is never color alone: badge = color + icon shape + label.
- Every control has an accessible name; icon only buttons use `IconButton` with `label`.
- Focus ring: 2px `--sy-focus`, offset 2px. Dialogs restore focus to their opener.
- Every action is a palette command (`useCommands`); global shortcuts live in `keymap.ts`. Plain key shortcuts never fire while typing.
- Every string comes from `strings` (`src/i18n/`), with `plural()` and the `format*` helpers for numbers, sizes, dates and durations.
- Destructive actions go through `confirm({ danger: true })`.
- Agent text renders as text, never HTML.
