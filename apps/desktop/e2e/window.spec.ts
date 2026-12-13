// The smallest window (spec 0033, AC-7): nothing sticks out of it, and what
// you came for has room.

/// <reference lib="dom" />
/// <reference lib="dom.iterable" />

import { expect, test, type Page } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { FOREVER, Yard, openApp, openWorkspace } from "./app.ts";

const s = strings.ui.shell;
const w = strings.work;

let yard: Yard;
test.use({ viewport: { width: 760, height: 480 } });
test.beforeEach(async () => {
  yard = new Yard();
  await yard.open();
});
test.afterEach(() => yard.close());

/** What reaches past the card it is in or past the window, or lies under the toolbar's buttons. */
function sticksOut(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const right = (el: Element) => el.getBoundingClientRect().right;
    const scrollsSideways = (el: Element): boolean => {
      for (let at = el.parentElement; at; at = at.parentElement) {
        if (/auto|scroll/.test(getComputedStyle(at).overflowX) && at.scrollWidth > at.clientWidth) return true;
      }
      return false;
    };
    const found: string[] = [];
    for (const el of document.querySelectorAll("main :is(h1, h2, button, a, input, textarea, select)")) {
      if (el.getBoundingClientRect().width === 0) continue;
      const card = el.closest(".sy-card, .sy-ws-card, .sy-inbox-card, .sy-compare-col");
      const edge = card ? right(card) : scrollsSideways(el) ? Infinity : window.innerWidth;
      if (right(el) > edge + 1) found.push(el.textContent.trim() || el.outerHTML.slice(0, 80));
    }
    const actions = document.querySelector(".sy-toolbar-actions")?.getBoundingClientRect();
    for (const el of document.querySelectorAll(".sy-toolbar-title h1, .sy-toolbar-detail > *")) {
      if (actions && actions.width > 0 && right(el) > actions.left) found.push(`toolbar: ${el.textContent}`);
    }
    return found;
  });
}

const width = (page: Page, selector: string) =>
  page.locator(selector).evaluate((el) => Math.round(el.getBoundingClientRect().width));

test("the smallest window has room for every screen", async ({ page }) => {
  const prompt = "Make the list of notes fast with ten thousand of them in it";
  await yard.start(
    "Ask before you run the tests",
    [
      { approval: { kind: "command", summary: "npm test", reason: "Checks", detail: { command: "npm test" } } },
      FOREVER,
    ],
    "needs_approval",
  );
  await yard.compare(prompt, [
    { write_file: { path: "app.js", contents: "one\ntwo\n" } },
    { status: "turn_done" },
    FOREVER,
  ]);
  await openApp(page);
  await expect(page.getByRole("heading", { name: prompt }).first()).toBeVisible();
  expect(await sticksOut(page), "board").toEqual([]);

  await page.getByRole("link", { name: new RegExp(`^${s.inbox}`) }).click();
  await expect(page.locator(".sy-inbox-card")).toBeVisible();
  expect(await sticksOut(page), "needs you").toEqual([]);
  expect(await width(page, ".sy-inbox-card")).toBeGreaterThan(400);

  await openWorkspace(page, prompt);
  for (const name of [w.workspace.terminal, w.workspace.changes, w.activity.tab, w.scripts.title, w.pr.tab]) {
    await page.getByRole("tab", { name: new RegExp(`^${name}`) }).click();
    if (name === w.workspace.changes) {
      await expect(page.locator(".sy-diff-table")).toContainText("two");
      expect(await width(page, ".sy-diff-main")).toBeGreaterThan(400);
    }
    expect(await sticksOut(page), name).toEqual([]);
  }

  const go = (name: string) => page.getByRole("complementary").getByRole("link", { name, exact: true }).click();
  for (const name of [s.usage, s.agents, s.settings, s.history]) {
    await go(name);
    await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
    expect(await sticksOut(page), name).toEqual([]);
  }
  await page.getByRole("button", { name: new RegExp(`^${prompt}`) }).click();
  await expect(page.getByText(w.compare.heading(2))).toBeVisible();
  expect(await sticksOut(page), "comparison").toEqual([]);
});
