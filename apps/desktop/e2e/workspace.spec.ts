// Working with one agent: messages, requests where the message box is, a
// merge that conflicts, and the story of what happened (spec 0032, AC-12 to
// AC-16; spec 0033).

import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { FOREVER, Yard, openApp, openWorkspace, terminalText } from "./app.ts";

const t = strings.work.workspace;
const AGENT = "Fake agent";
let yard: Yard;
test.beforeEach(async () => {
  yard = new Yard();
  await yard.open();
});
test.afterEach(() => yard.close());

const box = (page: Page) => page.getByRole("textbox", { name: t.followUp });

test("sends a message with Enter, and holds it back while the agent asks", async ({ page }) => {
  await yard.start(
    "Talk to me",
    [
      { status: "turn_done" },
      { expect_input: "hello there" },
      { print: "heard you\r\n" },
      { status: "question" },
      { expect_input: "now" },
    ],
    "turn_done",
  );
  await openApp(page);
  await openWorkspace(page, "Talk to me");
  await expect(box(page)).toBeFocused();
  await page.keyboard.type("hello there");
  await page.keyboard.press("Enter");
  await expect.poll(() => terminalText(page)).toContain("heard you");
  await expect(box(page)).toHaveValue("");

  await expect(page.getByText(t.compose.answerThere(AGENT))).toBeVisible();
  await box(page).fill("not yet");
  await page.keyboard.press("Enter");
  await expect(box(page)).toHaveValue("not yet");
  await expect(page.getByRole("button", { name: t.send, exact: true })).toBeDisabled();
  // What you wrote is still there when you come back.
  await page.getByRole("link", { name: strings.ui.shell.board }).click();
  await openWorkspace(page, "Talk to me");
  await expect(box(page)).toHaveValue("not yet");
});

test("puts a request where the message box is, and tells the whole story after", async ({ page }) => {
  const a = strings.approvals;
  await yard.start(
    "Run it",
    [
      {
        approval: {
          kind: "command",
          summary: "npm test",
          reason: "To see if it still works",
          detail: { command: "npm test" },
          on_deny: [{ status: "turn_done" }, FOREVER],
        },
      },
    ],
    "needs_approval",
  );
  await openApp(page);
  await openWorkspace(page, "Run it");
  const request = page.getByRole("region", { name: a.kinds.command });
  await expect(request.getByText("To see if it still works")).toBeVisible();
  await expect(box(page)).toBeHidden();
  await request.getByRole("textbox", { name: a.message }).fill("Use pnpm");
  await request.getByRole("button", { name: a.deny }).click();
  await expect(request).toBeHidden();
  await expect(box(page)).toBeVisible();

  await page.getByRole("tab", { name: strings.work.activity.tab }).click();
  const story = page.getByRole("list", { name: strings.work.activity.list });
  await expect(story.getByText("npm test")).toBeVisible();
  await expect(story.getByText(strings.work.activity.outcome.denied)).toBeVisible();
  await expect(story.getByText(a.said("Use pnpm"))).toBeVisible();
});

test("a merge that conflicts changes nothing, and the agent can be asked to resolve it", async ({ page }) => {
  const id = await yard.start(
    "Change the same line",
    [{ status: "turn_done" }, { expect_input: "git merge main" }, { print: "on it\r\n" }, FOREVER],
    "turn_done",
  );
  writeFileSync(join((await yard.workspace(id)).worktree_path, "app.js"), "theirs\n");
  yard.write("app.js", "mine\n");
  yard.git("commit", "-qam", "mine");
  const main = yard.git("rev-parse", "main");

  await openApp(page);
  await openWorkspace(page, "Change the same line");
  await page.getByRole("button", { name: t.merge, exact: true }).click();
  await page
    .getByRole("dialog", { name: t.mergeTitle("main") })
    .getByRole("button", { name: t.merge })
    .click();
  const conflict = page.getByRole("dialog", { name: t.conflictTitle(1) });
  await expect(conflict.getByText("app.js")).toBeVisible();
  expect(yard.git("rev-parse", "main")).toBe(main);
  expect((await yard.workspace(id)).state).toBe("ready");

  await conflict.getByRole("button", { name: t.conflictAsk(AGENT) }).click();
  await expect.poll(() => terminalText(page)).toContain("on it");
});
