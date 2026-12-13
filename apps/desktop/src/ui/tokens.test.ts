import { describe, expect, it } from "vitest";
import source from "./tokens.css?raw";

const css = `\n${source.replace(/\/\*[\s\S]*?\*\//g, "")}`;

type Rgba = [number, number, number, number];

/** The tokens of the first rule with this selector, outside any media query. */
function block(selector: string): Record<string, string> {
  const at = css.indexOf(`${selector} {`);
  const body = css.slice(css.indexOf("{", at) + 1, css.indexOf("}", at));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1] ?? "", m[2] ?? ""]));
}

function parse(color: string): Rgba {
  const hex = /^#([0-9a-f]{6})$/i.exec(color)?.[1];
  if (hex) {
    const n = Number.parseInt(hex, 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1];
  }
  const rgb = /^rgb\((\d+) (\d+) (\d+) \/ (\d+)%\)$/.exec(color);
  if (!rgb) throw new Error(`not a color: ${color}`);
  return [Number(rgb[1]), Number(rgb[2]), Number(rgb[3]), Number(rgb[4]) / 100];
}

/** What you see when `top` lies on the opaque `below`. */
function over([r, g, b, a]: Rgba, below: Rgba): Rgba {
  const mix = (t: number, u: number) => t * a + u * (1 - a);
  return [mix(r, below[0]), mix(g, below[1]), mix(b, below[2]), 1];
}

function luminance([r, g, b]: Rgba): number {
  const linear = (v: number) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4);
  return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
}

function contrast(a: Rgba, b: Rgba): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

const shared = block("\n:root");
const themes = {
  light: { ...shared, ...block(':root[data-theme="light"]') },
  dark: { ...shared, ...block(':root[data-theme="dark"]') },
};

const TONES = ["running", "waiting", "finished", "failed", "queued", "merged"];
const SURFACES = ["sidebar", "bg", "surface", "surface-raised", "surface-sunken"];
/** What buttons and the chosen segment are made of. */
const CONTROLS = ["control"];

/** [what is drawn, what it lies on (the last one is opaque), the least contrast] */
const PAIRS: [string, string[], number][] = [
  ...SURFACES.flatMap((s): [string, string[], number][] => [
    ["text", [s], 4.5],
    ["text-muted", [s], 4.5],
    ["text-faint", [s], 4.5],
    ["text", ["surface-hover", s], 4.5],
    ["text-muted", ["surface-selected", s], 4.5],
    ["text-faint", ["surface-selected", s], 4.5],
    ["accent-text", [s], 4.5],
    ["danger-text", [s], 4.5],
    ["focus", [s], 3],
    ["border-strong", [s], 3],
    ...TONES.map((t): [string, string[], number] => [`status-${t}`, [s], 4.5]),
    ...["running", "waiting", "finished", "failed", "neutral", "merged"].map((m): [string, string[], number] => [
      `mark-${m}`,
      [s],
      3,
    ]),
  ]),
  ...CONTROLS.flatMap((s): [string, string[], number][] => [
    ["text", [s], 4.5],
    ["text", ["surface-hover", s], 4.5],
    ["text-muted", [s], 4.5],
  ]),
  ["status-waiting", ["status-waiting-bg"], 4.5],
  ["status-failed", ["status-failed-bg"], 4.5],
  ...["running", "waiting", "finished", "failed", "neutral", "merged"].map((m): [string, string[], number] => [
    "on-mark",
    [`mark-${m}`],
    3,
  ]),
  ["on-ink", ["ink"], 4.5],
  ["on-ink", ["ink-hover"], 4.5],
  ["on-accent", ["accent"], 4.5],
  ["accent-text", ["accent-bg"], 4.5],
  ["text", ["accent-bg"], 4.5],
  ["on-danger", ["danger"], 4.5],
  ["on-danger", ["danger-hover"], 4.5],
  ["diff-add-text", ["diff-add-bg"], 4.5],
  ["diff-del-text", ["diff-del-bg"], 4.5],
  ["text-faint", ["diff-add-bg"], 4.5],
  ["text-faint", ["diff-del-bg"], 4.5],
  ["terminal-text", ["terminal-bg"], 4.5],
  ["terminal-text", ["terminal-raised"], 4.5],
  ["terminal-text-faint", ["terminal-bg"], 4.5],
  ["terminal-text", ["terminal-selection"], 4.5],
  ["terminal-text", ["ansi-bright-black"], 4.5],
  ["terminal-text", ["ansi-black"], 4.5],
  ...["red", "green", "yellow", "blue", "magenta", "cyan", "white"].flatMap((c): [string, string[], number][] => [
    [`ansi-${c}`, ["terminal-bg"], 4.5],
    [`ansi-bright-${c}`, ["terminal-bg"], 4.5],
  ]),
];

describe.each(Object.entries(themes))("the %s theme", (_, tokens) => {
  const color = (name: string) => parse(tokens[`--sy-${name}`] ?? `--sy-${name} is not set`);

  it("should keep every text, mark and edge readable", () => {
    const poor = PAIRS.map(([drawn, below, least]) => {
      const back = below.map(color).reduceRight((under, top) => over(top, under));
      const ratio = contrast(over(color(drawn), back), back);
      return { pair: `${drawn} on ${below.join(" on ")}`, ratio: Math.floor(ratio * 100) / 100, least };
    }).filter((p) => p.ratio < p.least);
    expect(poor).toEqual([]);
  });

  it("should define the same tokens as the other theme", () => {
    expect(Object.keys(block(':root[data-theme="light"]')).sort()).toEqual(
      Object.keys(block(':root[data-theme="dark"]')).sort(),
    );
  });
});

describe("the stylesheets", () => {
  const sheets = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });

  it("should take every color from the tokens", () => {
    const raw = Object.entries(sheets)
      .filter(([path]) => !path.endsWith("/tokens.css"))
      .flatMap(([path, sheet]) =>
        [...sheet.matchAll(/#[0-9a-f]{3,8}\b|\b(?:rgb|hsl|oklch|color-mix)a?\(/gi)].map((m) => `${path}: ${m[0]}`),
      );
    expect(Object.keys(sheets).length).toBeGreaterThan(8);
    expect(raw).toEqual([]);
  });
});
