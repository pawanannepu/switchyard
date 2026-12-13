// Several agents need you at once: every count agrees, and you can answer all
// of them from one page or right on the board (spec 0032, AC-3, AC-12 to
// AC-15; spec 0033).

import { expect, test } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { FOREVER, Yard, openApp } from "./app.ts";

const t = strings.approvals;
const need = strings.ui.shell.waiting;
let yard: Yard;
test.beforeEach(async () => {
  yard = new Yard();
  await yard.open();
});
test.afterEach(() => yard.close());

const COMMAND = "npm test -- --run && rm -rf coverage";
const DONE = [{ status: "turn_done" }, FOREVER];
const ask = (kind: string, summary: string, detail: object, reason?: string) => ({
  approval: { kind, summary, detail, ...(reason ? { reason } : {}), on_approve: DONE, on_deny: [{ exit: 9 }] },
});
const DATABASE = ask("question", "Which database?", {
  questions: [
    {
      question: "Which database?",
      options: [
        { label: "SQLite", description: "One file, no server" },
        { label: "Postgres", description: "A server of its own" },
      ],
    },
  ],
});

test("counts everyone who needs you once and answers them from one page", async ({ page }) => {
  // Oldest first, so each has to ask before the next one starts.
  const command = await yard.start(
    "Run the tests",
    [ask("command", COMMAND, { command: COMMAND }, "The change needs a clean test run")],
    "needs_approval",
  );
  const question = await yard.start("Pick a database", [DATABASE], "needs_answer");
  await yard.start("Fix the login", [{ status: "error" }, { detail: "401 Expired" }, FOREVER], "agent_error");
  await yard.start("Write the docs", [{ status: "running" }, { detail: "Editing README.md" }, FOREVER], "running");

  await openApp(page);
  const column = page.getByRole("region", { name: strings.work.board.groups.attention });
  await expect(column.getByRole("article")).toHaveCount(3);
  await expect(column.getByText("401 Expired")).toBeVisible();
  const inbox = page.getByRole("navigation", { name: strings.nav.main }).getByRole("link", { name: need(3) });
  await expect(inbox).toBeVisible();
  const projects = page.getByRole("navigation", { name: strings.ui.shell.projects });
  await expect(projects.getByRole("link", { name: `${yard.name} ${need(3)}` })).toBeVisible();

  await inbox.click();
  await expect(page.getByText(need(3)).first()).toBeVisible();
  await expect(page.getByRole("option")).toHaveCount(3);
  const detail = page.getByRole("region", { name: COMMAND });
  await expect(detail.getByText("The change needs a clean test run")).toBeVisible();
  // From the keyboard, without touching the mouse. Keys wait a moment after
  // another request came up, so that one is never answered by accident.
  await page.waitForTimeout(700);
  await page.keyboard.press("a");
  await expect.poll(async () => (await yard.workspace(command)).status).toBe("turn_done");
  await expect(page.getByRole("option")).toHaveCount(2);

  await page.getByRole("radio", { name: /SQLite/ }).check();
  await page.getByRole("button", { name: t.approveKinds.question }).click();
  await expect.poll(async () => (await yard.workspace(question)).status).toBe("turn_done");
  await expect(page.getByRole("link", { name: need(1) }).first()).toBeVisible();

  await page.getByRole("radio", { name: t.history }).click();
  await expect(page.getByRole("main").getByText(t.outcomes.approved, { exact: true })).toHaveCount(2);
});

test("answers on the board, where a card moves to your turn", async ({ page }) => {
  await yard.start("Run the tests", [ask("command", "npm test", { command: "npm test" })], "needs_approval");
  await yard.start("Pick a database", [DATABASE], "needs_answer");
  const edit = ask("file_edit", "a.ts", { path: "a.ts", diff: "-1\n+2" });
  await yard.start("Edit a file", [edit], "needs_approval");
  await openApp(page);
  const card = (name: string) => page.getByRole("article", { name });
  const turn = page.getByRole("region", { name: strings.work.board.groups.done });

  await card("Run the tests").getByRole("button", { name: t.approveKinds.command }).click();
  await expect(turn.getByRole("article", { name: "Run the tests" })).toBeVisible();
  await card("Pick a database").getByRole("button", { name: "SQLite" }).click();
  await expect(turn.getByRole("article", { name: "Pick a database" })).toBeVisible();

  // A diff has to be read first.
  await expect(card("Edit a file").getByRole("button", { name: t.approveKinds.file_edit })).toBeHidden();
  await card("Edit a file").getByRole("button", { name: strings.work.board.review }).click();
  const request = page.getByRole("region", { name: t.kinds.file_edit });
  await expect(request.getByText("+2")).toBeVisible();
});
