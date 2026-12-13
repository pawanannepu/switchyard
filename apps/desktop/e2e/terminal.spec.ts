// The terminals (spec 0032, AC-8 to AC-11): drawn in the size their agent
// uses, never resized by a look at them, and still there when it ended.

import { expect, test } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { FOREVER, Yard, openApp, openWorkspace, terminalText, terminals } from "./app.ts";

const t = strings.terminal;
const g = strings.work.boardGrid;
let yard: Yard;
test.beforeEach(async () => {
  yard = new Yard();
  await yard.open();
});
test.afterEach(() => yard.close());

test("shows an agent's terminal in its own size, and resizes it only where you work", async ({ page }) => {
  const id = await yard.start("Draw a box", [{ print: "top left\r\n" }, { status: "turn_done" }, FOREVER], "turn_done");
  const before = { cols: 101, rows: 33 };
  const run = (await yard.workspace(id)).live_run_id ?? "";
  await yard.client.call("run.resize", { run_id: run, ...before });
  await openApp(page);
  await page.getByRole("radio", { name: g.terminals }).click();
  await expect.poll(() => terminalText(page)).toBe("top left");
  const [preview] = await terminals(page);
  expect({ cols: preview?.cols, rows: preview?.rows }).toEqual(before);
  // Give a resize the time it would need.
  await page.waitForTimeout(600);
  expect(await yard.size(id)).toEqual(before);

  await openWorkspace(page, "Draw a box");
  await expect.poll(() => terminalText(page)).toBe("top left");
  await expect
    .poll(async () => {
      const [shown] = await terminals(page);
      const size = await yard.size(id);
      return shown?.cols === size.cols && shown.rows === size.rows && size.cols !== before.cols;
    })
    .toBe(true);
});

test("shows the last screen of an agent that drew full screen and ended", async ({ page }) => {
  await yard.start(
    "Draw it all",
    [{ print: "\u001b[?1049h\u001b[2J\u001b[5;3HThe last thing it drew" }, { print: "\u001b[?1049l" }, { exit: 0 }],
    "finished",
  );
  await openApp(page);
  await openWorkspace(page, "Draw it all");
  await expect.poll(() => terminalText(page)).toContain("The last thing it drew");
});

test("finds text, newest first, and goes back to the latest line", async ({ page }) => {
  const lines = Array.from({ length: 200 }, (_, i) => `line ${String(i + 1)}${i % 50 === 0 ? " needle" : ""}`);
  await yard.start(
    "Print a lot",
    [{ print: `${lines.join("\r\n")}\r\n` }, { status: "turn_done" }, FOREVER],
    "turn_done",
  );
  await openApp(page);
  await openWorkspace(page, "Print a lot");
  await expect.poll(() => terminalText(page)).toContain("line 200");
  await page.keyboard.press("Meta+f");
  const find = page.getByRole("textbox", { name: t.find });
  await find.fill("NEEDLE");
  await expect(page.getByText(t.matches(4, 4, false))).toBeVisible();
  await find.press("Enter");
  await expect(page.getByText(t.matches(3, 4, false))).toBeVisible();
  const latest = page.getByRole("button", { name: t.latest });
  await expect(latest).toBeVisible();
  await find.press("Escape");
  await expect(find).toBeHidden();
  await latest.click();
  await expect(latest).toBeHidden();
});

test("opens a link with Command and a click, asking first when it reads as another site", async ({ page }) => {
  const disguised = "\u001b]8;;http://localhost:9/elsewhere\u001b\\github.com/login\u001b]8;;\u001b\\";
  await yard.start(
    "Print links",
    [
      { status: "turn_done" },
      { expect_input: "go" },
      { print: `\u001b[2J\u001b[Hhttp://localhost:9/shown\r\n${disguised}\r\n` },
      FOREVER,
    ],
    "turn_done",
  );
  await page.addInitScript(() => {
    const page = globalThis as unknown as { opened: string[]; open: (url: string) => null };
    page.opened = [];
    page.open = (url) => (page.opened.push(url), null);
  });
  const opened = () => page.evaluate(() => (globalThis as unknown as { opened: string[] }).opened);
  await openApp(page);
  await openWorkspace(page, "Print links");
  await page.keyboard.type("go");
  await page.keyboard.press("Enter");
  await expect.poll(() => terminalText(page)).toContain("github.com/login");
  const screen = page.locator(".xterm-screen");
  const row = async (n: number) => {
    const height = (await screen.boundingBox())?.height ?? 0;
    return { x: 30, y: (height / ((await terminals(page))[0]?.rows ?? 1)) * (n + 0.5) };
  };

  await screen.hover({ position: await row(0) });
  await expect(page.getByText("http://localhost:9/shown")).toBeVisible();
  await screen.click({ position: await row(0) });
  expect(await opened()).toEqual([]);
  await screen.click({ position: await row(0), modifiers: ["Meta"] });
  expect(await opened()).toEqual(["http://localhost:9/shown"]);

  await screen.hover({ position: await row(1) });
  await screen.click({ position: await row(1), modifiers: ["Meta"] });
  const ask = page.getByRole("dialog", { name: t.linkTitle });
  await expect(ask).toContainText(t.linkBody("github.com/login", "localhost:9"));
  await ask.getByRole("button", { name: strings.ui.common.cancel }).click();
  await expect(ask).toBeHidden();
  expect(await opened()).toHaveLength(1);
});
