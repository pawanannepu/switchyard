// Every screen, menu and dialog against WCAG 2.2 AA, in both themes
// (spec 0006, AC-4; spec 0033).

import { expect, test, type Page } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { FOREVER, Yard, openApp, openWorkspace, problems } from "./app.ts";

const s = strings.ui.shell;
const w = strings.work;

async function menuItem(page: Page, menu: string | RegExp, item: string): Promise<void> {
  await page.getByRole("button", { name: menu }).first().click();
  await page.getByRole("menuitem", { name: item }).click();
}

for (const theme of ["light", "dark"] as const) {
  test.describe(`in the ${theme} theme`, () => {
    let yard: Yard;
    test.beforeEach(async ({ page }) => {
      yard = new Yard();
      await yard.open();
      await page.emulateMedia({ colorScheme: theme });
    });
    test.afterEach(() => yard.close());

    test("the screens have no accessibility problems", async ({ page }) => {
      await yard.start(
        "Ask first",
        [
          { approval: { kind: "command", summary: "npm test", reason: "Checks", detail: { command: "npm test" } } },
          FOREVER,
        ],
        "needs_approval",
      );
      await yard.start("Hit a wall", [{ status: "error" }, { detail: "401 Expired" }, FOREVER], "agent_error");
      await yard.start("Work on it", [{ status: "running" }, { detail: "Editing a.ts" }, FOREVER], "running");
      await openApp(page);
      await expect(page.getByRole("heading", { name: "Work on it" })).toBeVisible();
      expect(await problems(page), "board").toEqual([]);
      await page.keyboard.press("Meta+Shift+v");
      await expect(page.getByRole("radio", { name: w.boardGrid.terminals })).toBeChecked();
      expect(await problems(page), "terminals").toEqual([]);
      await page.keyboard.press("Meta+Shift+v");

      const go = (name: string) => page.getByRole("complementary").getByRole("link", { name, exact: true }).click();
      await page.getByRole("link", { name: new RegExp(`^${s.inbox}`) }).click();
      await expect(page.getByRole("listbox")).toBeVisible();
      expect(await problems(page), "inbox").toEqual([]);

      for (const name of [s.usage, s.agents, s.settings, s.history]) {
        await go(name);
        await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
        expect(await problems(page), name).toEqual([]);
      }
      await page.getByRole("searchbox").fill("wall");
      await expect(page.locator("mark").first()).toBeVisible();
      expect(await problems(page), "found in history").toEqual([]);

      await menuItem(page, w.projects.menu(yard.name), w.projectSettings.open);
      await expect(page.getByRole("heading", { level: 1, name: new RegExp(yard.name) })).toBeVisible();
      expect(await problems(page), "project settings").toEqual([]);
    });

    test("a workspace and a comparison have no accessibility problems", async ({ page }) => {
      const task = await yard.compare("Try two ways", [
        { write_file: { path: "app.js", contents: "one\ntwo\n" } },
        { event: { message: { role: "agent", text: "Done" } } },
        { status: "turn_done" },
        FOREVER,
      ]);
      await openApp(page);
      await openWorkspace(page, "Try two ways");
      const tabs = [w.workspace.terminal, w.workspace.changes, w.activity.tab, w.scripts.title, w.pr.tab, w.usage.tab];
      for (const name of tabs) {
        await page.getByRole("tab", { name: new RegExp(`^${name}`) }).click();
        await page.waitForTimeout(300);
        expect(await problems(page), name).toEqual([]);
      }
      await page.getByRole("button", { name: w.workspace.merge, exact: true }).click();
      await expect(page.getByRole("dialog")).toBeVisible();
      expect(await problems(page), "merge").toEqual([]);
      await page.keyboard.press("Escape");
      await menuItem(page, strings.ui.common.more, `${w.workspace.discard}…`);
      await expect(page.getByRole("dialog")).toBeVisible();
      expect(await problems(page), "discard").toEqual([]);
      await page.keyboard.press("Escape");

      await page.getByRole("complementary").getByRole("link", { name: s.history, exact: true }).click();
      await page.getByRole("button", { name: /^Try two ways/ }).click();
      await expect(page.getByText(w.compare.heading(2))).toBeVisible();
      expect(task).not.toBe("");
      expect(await problems(page), "comparison").toEqual([]);
    });

    test("menus and dialogs have no accessibility problems", async ({ page }) => {
      await yard.start("Work on it", [{ status: "running" }, FOREVER], "running");
      await openApp(page);
      await page.getByRole("heading", { name: "Work on it" }).click({ button: "right" });
      await expect(page.getByRole("menu")).toBeVisible();
      expect(await problems(page), "a card's menu").toEqual([]);
      await page.keyboard.press("Escape");

      const dialogs: [string, string, string][] = [
        ["Meta+n", w.task.newTitle, "new task"],
        ["Meta+Shift+o", w.projects.addTitle, "add project"],
        ["Meta+k", s.commandPalette, "palette"],
        ["?", strings.ui.shortcuts.title, "shortcuts"],
      ];
      for (const [keys, name, what] of dialogs) {
        await page.keyboard.press(keys);
        await expect(page.getByRole("dialog", { name })).toBeVisible();
        expect(await problems(page), what).toEqual([]);
        await page.keyboard.press("Escape");
        await expect(page.getByRole("dialog")).toBeHidden();
      }
    });
  });
}
