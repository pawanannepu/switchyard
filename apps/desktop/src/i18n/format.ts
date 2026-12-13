// Locale aware formatting helpers (spec 0006, AC-8). Every number, size,
// date and duration the UI shows goes through here.

/** The UI locale. English only until translations land. */
export const LOCALE = "en";

const plurals = new Intl.PluralRules(LOCALE);
const integer = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 0 });
const decimal = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1 });
const relative = new Intl.RelativeTimeFormat(LOCALE, { numeric: "auto" });
const dateTime = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium", timeStyle: "short" });
const time = new Intl.DateTimeFormat(LOCALE, { timeStyle: "short" });
const day = new Intl.DateTimeFormat(LOCALE, { weekday: "long", month: "long", day: "numeric" });
const dayAndYear = new Intl.DateTimeFormat(LOCALE, { weekday: "long", month: "long", day: "numeric", year: "numeric" });

/** The plural forms a message needs; `other` is always required. */
export interface PluralForms {
  zero?: string;
  one?: string;
  two?: string;
  few?: string;
  many?: string;
  other: string;
}

/** Pick the plural form for `count` and put the count in place of `#`. */
export function plural(count: number, forms: PluralForms): string {
  const rule = plurals.select(count);
  const form = (rule === "other" ? undefined : forms[rule]) ?? forms.other;
  return form.replaceAll("#", integer.format(count));
}

/** A whole number with grouping, such as 12,480. */
export function formatNumber(n: number): string {
  return integer.format(n);
}

/** A share of 1, such as 94%. Never all or nothing when it isn't. */
export function formatPercent(share: number): string {
  const percent = share > 0 && share < 1 ? Math.min(99, Math.max(1, Math.round(share * 100))) : share * 100;
  return `${integer.format(percent)}%`;
}

/** A byte count, such as 4.2 MB. */
export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? integer.format(value) : decimal.format(value)} ${units[unit] ?? "B"}`;
}

/** A duration in ms, such as 1h 4m, 3m 12s or 8s. */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${String(h)}h ${String(m)}m`;
  if (m > 0) return `${String(m)}m ${String(s)}s`;
  return `${String(s)}s`;
}

/** How long ago or how long for, in as little room as possible: now, 40s, 12m, 3h, 2d. */
export function formatAge(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 5) return "now";
  if (s < 60) return `${String(s)}s`;
  if (s < 3600) return `${String(Math.floor(s / 60))}m`;
  if (s < 86_400) return `${String(Math.floor(s / 3600))}h`;
  return `${String(Math.floor(s / 86_400))}d`;
}

/** Money in micro units of `currency`, such as $0.42. */
export function formatMoney(micros: number, currency: string): string {
  // Cents say enough, except about an amount smaller than that.
  const digits = micros > 0 && micros < 10_000 ? { maximumFractionDigits: 4 } : {};
  return new Intl.NumberFormat(LOCALE, { style: "currency", currency, ...digits }).format(micros / 1_000_000);
}

/** A date and time, such as Dec 12, 2026, 3:04 PM. */
export function formatDateTime(ms: number): string {
  return dateTime.format(ms);
}

/** A time of day, such as 3:04 PM. */
export function formatTime(ms: number): string {
  return time.format(ms);
}

/** A day, such as Today, Yesterday or Saturday, December 12. */
export function formatDay(ms: number, now: number = Date.now()): string {
  const midnight = (at: number) => new Date(at).setHours(0, 0, 0, 0);
  // A day is 23 or 25 hours long when the clocks change.
  const ago = Math.round((midnight(now) - midnight(ms)) / 86_400_000);
  if (ago === 0 || ago === 1) {
    const name = relative.format(-ago, "day");
    return name.charAt(0).toUpperCase() + name.slice(1);
  }
  return new Date(ms).getFullYear() === new Date(now).getFullYear() ? day.format(ms) : dayAndYear.format(ms);
}

/** How long ago, such as "5 minutes ago" or "yesterday". */
export function formatRelative(ms: number, now: number = Date.now()): string {
  const diff = (ms - now) / 1000;
  const abs = Math.abs(diff);
  if (abs < 45) return relative.format(Math.round(diff), "second");
  if (abs < 2700) return relative.format(Math.round(diff / 60), "minute");
  if (abs < 79200) return relative.format(Math.round(diff / 3600), "hour");
  if (abs < 86400 * 26) return relative.format(Math.round(diff / 86400), "day");
  return formatDateTime(ms);
}
