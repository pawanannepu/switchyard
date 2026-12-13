import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import { useWorkStore } from "../work/store.ts";
import { Welcome } from "./Welcome.tsx";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
const saved = vi.hoisted(() => vi.fn<(key: string, value: unknown) => Promise<void>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));
vi.mock("../../engine/settings.ts", () => ({ useSetting: () => false, saveSetting: saved }));
vi.mock("@tanstack/react-router", () => ({ useNavigate: () => () => Promise.resolve() }));

const t = strings.agents.welcome;
const p = strings.work.projects;
const project = { id: "prj_1", name: "x", repo_path: "/code/x", base_branch: "main" };
const agent = (id: string, detection: object) => ({
  id,
  display_name: id,
  capabilities: { launch: true },
  detection: { installed: true, ...detection },
});
const ready = {
  git: { ok: true, version: "2.48.1" },
  login_env: { status: "ok" },
  sandbox: { available: true },
};

function answer(replies: Record<string, unknown> = {}) {
  call.mockImplementation((method) => {
    const all: Record<string, unknown> = {
      "system.check": ready,
      "project.inspect": { path: "/code/x", base_branch: "main" },
      "project.add": { project },
      ...replies,
    };
    return method in all ? Promise.resolve(all[method]) : new Promise(() => undefined);
  });
}

const button = (name: string) => screen.getByRole("button", { name });
const heading = (page: 0 | 1 | 2 | 3) => screen.findByRole("heading", { name: t.pages[page].title });
const sent = (method: string) => call.mock.calls.filter(([m]) => m === method).map(([, params]) => params);

async function projectStep() {
  const user = userEvent.setup();
  render(<Welcome />);
  await user.click(button(t.next));
  await user.click(button(t.next));
  await user.type(screen.getByLabelText(p.path), "/code/x");
  return user;
}

describe("Welcome", () => {
  beforeEach(() => {
    // jsdom has <dialog> but not its methods; without them the content stays hidden.
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    call.mockReset();
    saved.mockReset().mockResolvedValue(undefined);
    useEngineStore.setState({ connection: { state: "connected" } });
    useWorkStore.setState({ loaded: true, projects: {}, projectOrder: [], agents: [] });
  });
  afterEach(cleanup);

  it("should start on Continue, so Return goes on and doesn't skip the setup", async () => {
    answer();
    const user = userEvent.setup();
    const { container } = render(<Welcome />);
    expect(await heading(0)).toBeDefined();
    expect(document.activeElement).toBe(button(t.next));
    await screen.findByText(t.machine.gitOk("2.48.1"));
    expect((await axe.run(container, { rules: { "color-contrast": { enabled: false } } })).violations).toEqual([]);
    await user.keyboard("{Enter}");
    expect(await heading(1)).toBeDefined();
    expect(saved).not.toHaveBeenCalled();
    expect(screen.getByText(t.steps[1]).getAttribute("aria-current")).toBe("step");
  });

  it("should say what is wrong with this Mac and check again", async () => {
    answer({ "system.check": { ...ready, git: { ok: false, message: "Install git 2.38 or newer" } } });
    const user = userEvent.setup();
    render(<Welcome />);
    await screen.findByText("Install git 2.38 or newer");
    answer();
    await user.click(button(strings.agents.checkAgain));
    expect(await screen.findByText(t.machine.gitOk("2.48.1"))).toBeDefined();
  });

  it("should initialize a plain folder and go on to the first task", async () => {
    answer({
      "project.inspect": {
        path: "/code/x",
        base_branch: "main",
        init: { existing_repo: false, files: 2, ignores: [], nested_repos: [] },
      },
    });
    const user = await projectStep();
    await user.click(await screen.findByRole("button", { name: p.init.add }));
    expect(sent("project.add")).toEqual([
      { path: "/code/x", init: { message: p.init.messageDefault, ignore_suggested: true } },
    ]);
    expect(await heading(3)).toBeDefined();
  });

  it("should add a repository with no initialize fields, and not twice after going back", async () => {
    answer();
    const user = await projectStep();
    await waitFor(() => {
      expect(button(p.add)).toHaveProperty("disabled", false);
    });
    expect(screen.queryByLabelText(p.init.message)).toBeNull();
    await user.click(button(p.add));
    expect(sent("project.add")).toEqual([{ path: "/code/x" }]);
    await heading(3);
    await user.click(button(t.back));
    expect(screen.getByText("/code/x")).toBeDefined();
    await user.click(button(t.next));
    expect(await heading(3)).toBeDefined();
    expect(sent("project.add")).toHaveLength(1);
  });

  it("should start the task with an agent that is signed in, and be done", async () => {
    answer({ "task.create": { task: {}, workspaces: [] } });
    useWorkStore.setState({
      agents: [agent("codex", { signed_in: "no" }), agent("claude", { signed_in: "unknown" })] as never,
    });
    const user = await projectStep();
    await waitFor(() => {
      expect(button(p.add)).toHaveProperty("disabled", false);
    });
    await user.click(button(p.add));
    await heading(3);
    const prompt = screen.getByLabelText(strings.work.task.prompt);
    expect(document.activeElement).toBe(prompt);
    expect(button(t.start)).toHaveProperty("disabled", true);
    await user.type(prompt, "Add a flag");
    await user.click(button(t.start));
    expect(sent("task.create")).toEqual([
      { project_id: "prj_1", prompt: "Add a flag", agents: [{ agent_id: "claude", options: {} }] },
    ]);
    await user.click(button(t.finish));
    expect(saved).toHaveBeenCalledWith("onboarding.done", true);
  });
});
