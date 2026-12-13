// The model list in New task, from a real agent process through the real engine (spec 0014, AC-5).

import { execFileSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { createEngineClient, webSocketTransport, type EngineClient } from "@switchyard/protocol";
import { strings } from "../src/strings.ts";
import { BRIDGE_ENV } from "./global-setup.ts";

const t = strings.work.task;
const port = () => process.env[BRIDGE_ENV.port] ?? "";
const token = () => encodeURIComponent(process.env[BRIDGE_ENV.token] ?? "");
let dir = "";
let client: EngineClient;
let agentId = "";

test.beforeEach(async () => {
  dir = mkdtempSync("/tmp/sy-models-");
  const program = join(dir, "agent");
  // Lists 200 models; as an agent, it writes down the arguments it was started with.
  writeFileSync(
    program,
    `#!/bin/sh
case "$1" in
  --version) echo 1.0.0 ;;
  models) printf 'fast-1\\tFast One\\n'; i=0; while [ $i -lt 199 ]; do echo "vendor/model-$i"; i=$((i+1)); done ;;
  *) printf '%s\\n' "$@" > args.txt ;;
esac
`,
  );
  chmodSync(program, 0o755);
  writeFileSync(join(dir, "app.js"), "1\n");
  const git = (...args: string[]) => execFileSync("git", ["-C", dir, ...args]);
  git("init", "-q", "-b", "main");
  git("add", "app.js");
  git("-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "-m", "x");

  client = createEngineClient(webSocketTransport(`ws://127.0.0.1:${port()}/?token=${token()}`));
  const connected = new Promise<void>((resolve) => {
    client.on("host.connection", (c) => {
      if (c.state === "connected") resolve();
    });
  });
  await connected;
  const config = { name: "Lister", program, args: ["--model={model}", "{prompt}"], models_args: ["models"] };
  agentId = (await client.call("agent.add", { config: config })).agent_id;
  await client.call("project.add", { path: dir });
});
test.afterEach(async () => {
  await client.call("agent.remove", { agent_id: agentId });
  client.close();
  rmSync(dir, { recursive: true, force: true });
});

test("lists the agent's models, filters them, and starts the task with the chosen one", async ({ page }) => {
  await page.goto(`/?bridge=${port()}&token=${token()}`);
  await page.getByRole("button", { name: t.new, exact: true }).first().click();
  const dialog = page.getByRole("dialog", { name: t.newTitle });
  await dialog.getByLabel(t.project).selectOption({ label: dir.split("/").pop() ?? "" });
  await dialog.getByLabel(`${t.agent} 1`).selectOption(agentId);
  await expect(dialog.getByText(t.models.count(200, "Lister"))).toBeVisible();

  const model = dialog.getByRole("combobox", { name: `${t.model} 1` });
  await model.click();
  const list = dialog.getByRole("listbox");
  await expect(list.getByRole("option")).toHaveCount(201);
  // The whole list is on screen, not cut off by the dialog.
  const box = await list.boundingBox();
  const size = page.viewportSize();
  expect(box && size && box.y >= 0 && box.y + box.height <= size.height && box.height > 150).toBe(true);
  const atEnd = list.getByRole("option").last();
  await atEnd.scrollIntoViewIfNeeded();
  await expect(atEnd).toBeInViewport();

  // Escape closes the list and leaves the dialog open.
  await model.press("Escape");
  await expect(list).toBeHidden();
  await expect(dialog).toBeVisible();

  await model.pressSequentially("fast");
  await expect(list.getByRole("option")).toHaveText([/Fast One/, strings.ui.combobox.useTyped("fast")]);
  await model.press("Enter");
  await expect(model).toHaveValue("fast-1");

  await dialog.getByLabel(t.prompt).fill("say hi");
  await dialog.getByRole("button", { name: t.start }).click();
  await expect(dialog).toBeHidden();
  const { workspaces } = await client.call("workspace.list", { include_closed: true });
  const workspace = workspaces.find((w) => w.agent_id === agentId);
  const args = join(workspace?.worktree_path ?? "", "args.txt");
  await expect.poll(() => existsSync(args) && readFileSync(args, "utf8")).toBe("--model=fast-1\nsay hi\n");
});
