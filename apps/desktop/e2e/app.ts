// What the browser tests share: the app on its bridge, a client of their own
// to set things up with, and a throwaway repository.

import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { expect, type Page } from "@playwright/test";
import { createEngineClient, webSocketTransport, type EngineClient, type Workspace } from "@switchyard/protocol";
import { strings } from "../src/strings.ts";
import { BRIDGE_ENV } from "./global-setup.ts";

/** The page's query for a bridge, the running engine's by default. */
export function bridgeQuery(which: { port: string; token: string } = BRIDGE_ENV): string {
  const port = process.env[which.port];
  const token = process.env[which.token];
  if (!port || !token) throw new Error("global setup did not start the dev bridge");
  return `?bridge=${port}&token=${encodeURIComponent(token)}`;
}

/** Open the app on the board. */
export async function openApp(page: Page, which?: { port: string; token: string }): Promise<void> {
  await page.goto(`/${bridgeQuery(which)}`);
  await expect(page.getByRole("heading", { level: 1, name: strings.ui.shell.board })).toBeVisible();
}

/** One step of the scripted agent (`crates/sy-adapters/fake`). */
export type Step = Record<string, unknown>;
/** The agent goes on to the end of time. */
export const FOREVER: Step = { expect_input: "a line nobody types" };

/** A project of its own in a throwaway repository, and tasks in it. */
export class Yard {
  readonly dir = mkdtempSync("/tmp/sy-yard-");
  readonly name = this.dir.split("/").pop() ?? "";
  client!: EngineClient;
  projectId = "";
  private readonly ids: string[] = [];

  git(...args: string[]): string {
    const me = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
    return execFileSync("git", ["-C", this.dir, ...me, ...args], { encoding: "utf8" });
  }

  write(file: string, text: string): void {
    writeFileSync(join(this.dir, file), text);
  }

  async open(): Promise<void> {
    this.write("app.js", "one\n");
    this.git("init", "-q", "-b", "main");
    this.git("add", "-A");
    this.git("commit", "-q", "-m", "x");
    const query = new URLSearchParams(bridgeQuery());
    const [port, token] = [query.get("bridge") ?? "", encodeURIComponent(query.get("token") ?? "")];
    this.client = createEngineClient(webSocketTransport(`ws://127.0.0.1:${port}/?token=${token}`));
    await new Promise<void>((resolve) => {
      this.client.on("host.connection", (c) => {
        if (c.state === "connected") resolve();
      });
    });
    this.projectId = (await this.client.call("project.add", { path: this.dir })).project.id;
  }

  async close(): Promise<void> {
    for (const id of this.ids) {
      // Merged ones are gone already.
      await this.client.call("workspace.discard", { workspace_id: id, confirm: true }).catch(() => {});
    }
    await this.client.call("project.archive", { project_id: this.projectId });
    this.client.close();
    rmSync(this.dir, { recursive: true, force: true });
  }

  /** Start the scripted agent on a task, and wait until it has `status`. */
  async start(prompt: string, script: Step[], status?: Workspace["status"]): Promise<string> {
    const { workspaces } = await this.client.call("task.create", {
      project_id: this.projectId,
      prompt,
      agents: [{ agent_id: "fake", options: { script } }],
    });
    const id = workspaces[0]?.id ?? "";
    this.ids.push(id);
    if (status) await expect.poll(async () => (await this.workspace(id)).status, { timeout: 20_000 }).toBe(status);
    return id;
  }

  /** Let two scripted agents work on one task, and wait until it is your turn. */
  async compare(prompt: string, script: Step[]): Promise<string> {
    const agent = { agent_id: "fake", options: { script } };
    const { task, workspaces } = await this.client.call("task.create", {
      project_id: this.projectId,
      prompt,
      agents: [agent, agent],
    });
    for (const { id } of workspaces) {
      this.ids.push(id);
      await expect.poll(async () => (await this.workspace(id)).status, { timeout: 20_000 }).toBe("turn_done");
    }
    return task.id;
  }

  async workspace(id: string): Promise<Workspace> {
    return (await this.client.call("workspace.get", { workspace_id: id })).workspace;
  }

  /** The size the workspace's agent draws in. */
  async size(id: string): Promise<{ cols: number; rows: number }> {
    const run = (await this.workspace(id)).live_run_id ?? "";
    const { cols, rows } = await this.client.call("run.attach", { run_id: run });
    return { cols: cols ?? 0, rows: rows ?? 0 };
  }
}

/** Open a workspace from the sidebar. */
export async function openWorkspace(page: Page, title: string): Promise<void> {
  const projects = page.getByRole("navigation", { name: strings.ui.shell.projects });
  // Agents that compete share a title.
  await projects
    .getByRole("link", { name: new RegExp(`^${title},`) })
    .first()
    .click();
  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
}

interface Shown {
  text: string;
  cols: number;
  rows: number;
  fontSize: number;
}

/** What the terminals on the page show (see `terminal/registry.ts`). */
export function terminals(page: Page): Promise<Shown[]> {
  return page.evaluate(() => {
    interface Term {
      cols: number;
      rows: number;
      options: { fontSize: number };
      buffer: {
        active: {
          length: number;
          getLine: (i: number) => { translateToString: (trim: boolean) => string } | undefined;
        };
      };
    }
    const all = (globalThis as unknown as { __SY_TERMINALS__: Map<string, { term: Term }> }).__SY_TERMINALS__;
    return [...all.values()].map(({ term }) => ({
      cols: term.cols,
      rows: term.rows,
      fontSize: term.options.fontSize,
      text: Array.from({ length: term.buffer.active.length }, (_, i) =>
        (term.buffer.active.getLine(i)?.translateToString(true) ?? "").trimEnd(),
      )
        .join("\n")
        .trimEnd(),
    }));
  });
}

/** The text of the one terminal on the page. */
export const terminalText = async (page: Page): Promise<string> => (await terminals(page))[0]?.text ?? "";

const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");

/** What is wrong with the page for someone who sees, hears or moves differently (WCAG 2.2 AA). */
export async function problems(page: Page): Promise<string[]> {
  // Text that is still fading in has too little contrast for a moment.
  await page.waitForTimeout(350);
  await page.evaluate(axe);
  return page.evaluate(async () => {
    interface Result {
      id: string;
      nodes: { target: string[]; html: string; failureSummary: string }[];
    }
    const run = (
      globalThis as unknown as { axe: { run: (c: unknown, o: unknown) => Promise<{ violations: Result[] }> } }
    ).axe.run;
    const { violations } = await run(
      // xterm.js draws what an agent wrote; its own contrast setting covers it.
      { exclude: [[".xterm"]] },
      { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"] },
    );
    return violations.flatMap((v) =>
      v.nodes
        // A divider between two landmarks is in neither, and a menu belongs to
        // the button it opened from.
        .filter((n) => !(v.id === "region" && /sy-split-handle|role="menu"/.test(n.html)))
        .map((n) => `${v.id}: ${n.target.join(" ")}\n${n.failureSummary}`),
    );
  });
}
