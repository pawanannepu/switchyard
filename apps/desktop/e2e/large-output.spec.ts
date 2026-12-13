// A terminal with a full replay must not cost the app its one engine
// connection (spec 0001, AC-11).

import { execFileSync } from "node:child_process";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { createEngineClient, webSocketTransport, type EngineClient } from "@switchyard/protocol";
import { strings } from "../src/strings.ts";
import { BRIDGE_ENV } from "./global-setup.ts";

const port = () => process.env[BRIDGE_ENV.port] ?? "";
const token = () => encodeURIComponent(process.env[BRIDGE_ENV.token] ?? "");
let dir = "";
let client: EngineClient;
let agentId = "";
let workspaceId = "";

test.beforeEach(async () => {
  dir = mkdtempSync("/tmp/sy-large-");
  const program = join(dir, "agent");
  // Prints 3 MiB, then waits like an agent between turns.
  writeFileSync(
    program,
    `#!/bin/sh
[ "$1" = --version ] && { echo 1.0.0; exit; }
yes 'a long line of agent output, over and over and over again' | head -c 3145728
echo; echo all-printed
exec cat
`,
  );
  chmodSync(program, 0o755);
  writeFileSync(join(dir, "app.js"), "1\n");
  const git = (...args: string[]) => execFileSync("git", ["-C", dir, ...args]);
  git("init", "-q", "-b", "main");
  git("add", "app.js");
  git("-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "-m", "x");

  client = createEngineClient(webSocketTransport(`ws://127.0.0.1:${port()}/?token=${token()}`));
  await new Promise<void>((resolve) => {
    client.on("host.connection", (c) => {
      if (c.state === "connected") resolve();
    });
  });
  agentId = (await client.call("agent.add", { config: { name: "Chatty", program, args: ["{prompt}"] } })).agent_id;
  const { project } = await client.call("project.add", { path: dir });
  const created = await client.call("task.create", {
    project_id: project.id,
    prompt: "print a lot",
    agents: [{ agent_id: agentId, options: {} }],
  });
  workspaceId = created.workspaces[0]?.id ?? "";
});
test.afterEach(async () => {
  await client.call("workspace.discard", { workspace_id: workspaceId, confirm: true });
  await client.call("agent.remove", { agent_id: agentId });
  client.close();
  rmSync(dir, { recursive: true, force: true });
});

test("opens the terminal of an agent that printed megabytes and stays connected", async ({ page }) => {
  // Wait for all of it, so the terminal has as much as it gets.
  await expect
    .poll(
      async () => {
        const { runs } = await client.call("workspace.get", { workspace_id: workspaceId });
        const id = runs[0]?.id;
        return id ? atob((await client.call("run.attach", { run_id: id })).replay_b64) : "";
      },
      { timeout: 20_000 },
    )
    .toContain("all-printed");

  await page.goto(`/?bridge=${port()}&token=${token()}`);
  await page.getByRole("main").getByRole("link", { name: "print a lot" }).click();
  await expect(page.getByRole("region", { name: strings.work.workspace.terminalLabel("print a lot") })).toBeVisible();

  // Anything that asks the engine still works, and the app never said it stopped.
  await page.waitForTimeout(1500);
  const engine = page.getByRole("link", {
    name: new RegExp(`${strings.ui.shell.engine}: ${strings.connection.connected}`),
  });
  await expect(engine).toBeVisible();
  await expect(page.getByText(strings.terminal.gone)).toBeHidden();
  await page.getByRole("tab", { name: strings.work.workspace.changes }).click();
  await expect(page.getByText(strings.work.diff.none)).toBeVisible();
});
