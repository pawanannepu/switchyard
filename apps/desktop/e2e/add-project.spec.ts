// Adding a folder with no commits (not a repository, or an empty one), against the real engine and
// real git (spec 0007, AC-14).

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { BRIDGE_ENV } from "./global-setup.ts";

const t = strings.work.projects;
let dir = "";

test.beforeEach(() => {
  dir = mkdtempSync("/tmp/sy-project-");
  writeFileSync(join(dir, "index.js"), "1\n");
});
test.afterEach(() => {
  rmSync(dir, { recursive: true, force: true });
});

const git = (...args: string[]) => execFileSync("git", ["-C", dir, ...args], { encoding: "utf8" });

async function openDialog(page: Page) {
  const port = process.env[BRIDGE_ENV.port] ?? "";
  const token = process.env[BRIDGE_ENV.token] ?? "";
  await page.goto(`/?bridge=${port}&token=${encodeURIComponent(token)}`);
  await page.getByRole("button", { name: t.add }).first().click();
  return page.getByRole("dialog", { name: t.addTitle });
}

test("initializes a plain folder, leaving out node_modules, and opens the project", async ({ page }) => {
  mkdirSync(join(dir, "node_modules"));
  writeFileSync(join(dir, "node_modules/a.js"), "1\n");
  const dialog = await openDialog(page);
  await expect(dialog.getByLabel(t.init.message)).toHaveCount(0);
  await dialog.getByLabel(t.path).fill(dir);
  await expect(dialog.getByText(t.init.explain(1))).toBeVisible();
  await expect(dialog.getByRole("checkbox")).toBeChecked();
  expect(existsSync(join(dir, ".git"))).toBe(false);

  await dialog.getByRole("button", { name: t.init.add }).click();

  await expect(dialog).toBeHidden();
  await expect(page.getByText(t.init.added(dir.split("/").pop() ?? ""))).toBeVisible();
  expect(git("ls-files")).toBe(".gitignore\nindex.js\n");
  expect(git("log", "--format=%s")).toBe(`${t.init.messageDefault}\n`);
});

test("adds an existing repository with no initialize fields", async ({ page }) => {
  git("init", "-q", "-b", "trunk");
  git("-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", "x");
  const dialog = await openDialog(page);
  await dialog.getByLabel(t.path).fill(dir);
  await expect(dialog.getByLabel(t.baseBranch)).toHaveAttribute("placeholder", "trunk");
  await expect(dialog.getByLabel(t.init.message)).toHaveCount(0);
  await dialog.getByRole("button", { name: t.add }).click();
  await expect(dialog).toBeHidden();
});

test("makes the first commit in a repository that has none", async ({ page }) => {
  git("init", "-q", "-b", "trunk");
  const dialog = await openDialog(page);
  await dialog.getByLabel(t.path).fill(dir);
  await expect(dialog.getByText(/has no commits yet/)).toBeVisible();
  await dialog.getByRole("button", { name: t.init.addEmptyRepo }).click();
  await expect(dialog).toBeHidden();
  expect(git("log", "--format=%s", "trunk")).toBe(`${t.init.messageDefault}\n`);
  expect(git("ls-files")).toBe("index.js\n");
});
