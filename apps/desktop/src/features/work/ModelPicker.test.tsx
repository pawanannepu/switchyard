import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentModelsResult } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { ModelPicker } from "./ModelPicker.tsx";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));

const t = strings.work.task.models;
const listed: AgentModelsResult = {
  takes_model: true,
  models: [
    { id: "opus", name: "Opus 5.5", description: "For complex work" },
    { id: "vendor/opus-mini" },
    { id: "vendor/fast" },
  ],
};

// Answers are kept per agent and project, so each test has a project of its own.
let project = 0;
const chosen = vi.fn<(model: string) => void>();

function Picker() {
  const [model, setModel] = useState("");
  return (
    <ModelPicker
      agentId="a1"
      agentName="Agent"
      projectId={`prj_${String(project)}`}
      label="Model"
      value={model}
      onChange={(m) => {
        chosen(m);
        setModel(m);
      }}
    />
  );
}

function setup() {
  render(<Picker />);
  return { user: userEvent.setup(), field: screen.getByRole<HTMLInputElement>("combobox", { name: "Model" }) };
}
const options = () => screen.getAllByRole("option").map((o) => o.textContent);

describe("ModelPicker", () => {
  beforeEach(() => {
    project += 1;
    chosen.mockReset();
    call.mockReset().mockResolvedValue(listed);
    HTMLElement.prototype.scrollIntoView = () => undefined;
  });
  afterEach(cleanup);

  it("should list what the agent answered and set the model you pick", async () => {
    const { user, field } = setup();
    expect(screen.getByRole("status").textContent).toBe(t.asking("Agent"));
    await screen.findByText(t.count(3, "Agent"));
    expect(call.mock.calls).toEqual([["agent.models", { agent_id: "a1", project_id: `prj_${String(project)}` }]]);
    await user.click(field);
    expect(options()).toEqual([
      t.default + t.defaultHint("Agent"),
      "Opus 5.5opusFor complex work",
      "vendor/opus-mini",
      "vendor/fast",
    ]);
    await user.click(screen.getByRole("option", { name: /Opus 5.5/ }));
    expect(field.value).toBe("opus");
    expect(screen.queryByRole("listbox")).toBeNull();

    // Opening it again shows everything, with the choice marked.
    await user.click(field);
    expect(options()).toHaveLength(4);
    expect(screen.getByRole("option", { selected: true }).textContent).toContain("Opus 5.5");
  });

  it("should filter while typing and pick with the keyboard", async () => {
    const { user, field } = setup();
    await screen.findByText(t.count(3, "Agent"));
    await user.type(field, "OPUS");
    expect(options()).toEqual([
      "Opus 5.5opusFor complex work",
      "vendor/opus-mini",
      strings.ui.combobox.useTyped("OPUS"),
    ]);
    await user.keyboard("{ArrowDown}");
    expect(field.getAttribute("aria-activedescendant")).toBe(
      screen.getByRole("option", { name: "vendor/opus-mini" }).id,
    );
    await user.keyboard("{Enter}");
    expect(field.value).toBe("vendor/opus-mini");
  });

  it("should accept a name the agent doesn't list, and say so", async () => {
    const { user, field } = setup();
    await screen.findByText(t.count(3, "Agent"));
    await user.type(field, "my-own/model");
    await user.click(screen.getByRole("option", { name: strings.ui.combobox.useTyped("my-own/model") }));
    expect(chosen).toHaveBeenLastCalledWith("my-own/model");
    expect(screen.getByRole("status").textContent).toBe(t.notListed("Agent", "my-own/model"));
  });

  it("should treat text with a space as a search, not a name", async () => {
    const { user, field } = setup();
    await screen.findByText(t.count(3, "Agent"));
    await user.type(field, "mini vendor");
    expect(options()).toEqual(["vendor/opus-mini"]);
    expect(screen.getByRole("status").textContent).toBe(t.notAName("mini vendor"));
  });

  it("should close only its list on Escape", async () => {
    const outer = vi.fn();
    const { user, field } = setup();
    document.body.addEventListener("keydown", outer);
    await user.click(field);
    outer.mockReset();
    await user.keyboard("{Escape}");
    document.body.removeEventListener("keydown", outer);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(outer).not.toHaveBeenCalled();
  });

  it("should give the agent's reason when there is no list, and ask again", async () => {
    call.mockResolvedValueOnce({ takes_model: true, models: [], problem: "sign in first" });
    const { user, field } = setup();
    await screen.findByText(t.noList("Agent", "sign in first"), { exact: false });
    await user.type(field, "x");
    expect(within(screen.getByRole("listbox")).getByText(strings.ui.combobox.useTyped("x"))).toBeDefined();
    await user.clear(field);
    await user.click(screen.getByRole("button", { name: strings.ui.common.retry }));
    await screen.findByText(t.count(3, "Agent"));
  });

  it("should turn itself off for an agent that takes no model", async () => {
    call.mockResolvedValue({ takes_model: false, models: [], problem: "no command" });
    const { field } = setup();
    await waitFor(() => {
      expect(field.disabled).toBe(true);
    });
    expect(screen.getByRole("status").textContent).toBe(t.notTaken("Agent"));
  });
});
