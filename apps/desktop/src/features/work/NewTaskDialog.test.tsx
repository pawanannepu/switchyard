import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentInfo, Project } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { openNewTask } from "./dialogs.ts";
import { NewTaskDialog } from "./NewTaskDialog.tsx";
import { useWorkStore } from "./store.ts";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));
vi.mock("@tanstack/react-router", () => ({ useNavigate: () => () => Promise.resolve() }));

const t = strings.work.task;

function agent(id: string, name: string): AgentInfo {
  return {
    id,
    display_name: name,
    capabilities: { launch: true, approvals: false, resume: false, events: false, status_source: "patterns" },
    detection: { installed: true, signed_in: "unknown", checked_at: 1 },
  };
}

describe("NewTaskDialog", () => {
  beforeEach(() => {
    // jsdom has <dialog> but not its methods; without them the content stays hidden.
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    HTMLElement.prototype.scrollIntoView = () => undefined;
    call.mockReset().mockImplementation((method, params) => {
      if (method === "project.branches") return Promise.resolve({ branches: ["main"] });
      if (method === "agent.models") {
        const { agent_id } = params as { agent_id: string };
        return Promise.resolve({ takes_model: true, models: [{ id: `${agent_id}/model` }] });
      }
      return new Promise(() => undefined);
    });
    useWorkStore.setState({
      projects: { prj_1: { id: "prj_1", name: "x", base_branch: "main" } as unknown as Project },
      projectOrder: ["prj_1"],
      agents: [agent("one", "One"), agent("two", "Two")],
    });
    openNewTask("prj_1", "do it");
  });
  afterEach(cleanup);

  it("should offer the chosen agent's own models and start the task with the one you pick", async () => {
    const user = userEvent.setup();
    render(<NewTaskDialog />);
    const model = () => screen.getByRole<HTMLInputElement>("combobox", { name: `${t.model} 1` });
    await screen.findByText(t.models.count(1, "One"));
    await user.click(model());
    await user.click(screen.getByRole("option", { name: "one/model" }));
    expect(model().value).toBe("one/model");

    // Another agent: its own list, and the first one's model is gone.
    await user.selectOptions(screen.getByRole("combobox", { name: `${t.agent} 1` }), "two");
    await screen.findByText(t.models.count(1, "Two"));
    expect(model().value).toBe("");
    await user.click(model());
    expect(screen.queryByRole("option", { name: "one/model" })).toBeNull();
    await user.type(model(), "two mod");
    expect(screen.getByRole("button", { name: t.start })).toHaveProperty("disabled", true);
    await user.click(screen.getByRole("option", { name: "two/model" }));

    await user.click(screen.getByRole("button", { name: t.start }));
    expect(call).toHaveBeenCalledWith("task.create", {
      project_id: "prj_1",
      prompt: "do it",
      agents: [{ agent_id: "two", options: { model: "two/model" } }],
    });
  });
});
