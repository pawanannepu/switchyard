import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEngineStore } from "../../engine/store.ts";
import { strings } from "../../strings.ts";
import { useWorkStore } from "../work/store.ts";
import { Welcome } from "./Welcome.tsx";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));
vi.mock("../../engine/settings.ts", () => ({ useSetting: () => false, saveSetting: () => Promise.resolve() }));
vi.mock("@tanstack/react-router", () => ({ useNavigate: () => () => Promise.resolve() }));

const t = strings.agents.welcome;
const p = strings.work.projects;

async function projectStep(init: boolean) {
  call.mockImplementation((method) => {
    if (method === "project.inspect") {
      return Promise.resolve({
        path: "/code/x",
        base_branch: "main",
        ...(init ? { init: { existing_repo: false, files: 2, ignores: [], nested_repos: [] } } : {}),
      });
    }
    if (method === "project.add") return Promise.resolve({ project: { id: "prj_1", name: "x" } });
    return new Promise(() => undefined);
  });
  const user = userEvent.setup();
  render(<Welcome />);
  await user.click(screen.getByRole("button", { name: t.next }));
  await user.click(screen.getByRole("button", { name: t.next }));
  await user.type(screen.getByLabelText(p.path), "/code/x");
  return user;
}

const added = () => call.mock.calls.filter(([m]) => m === "project.add").map(([, params]) => params);

describe("Welcome's project step", () => {
  beforeEach(() => {
    // jsdom has <dialog> but not its methods; without them the content stays hidden.
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    call.mockReset();
    useEngineStore.setState({ connection: { state: "connected" } });
    useWorkStore.setState({ loaded: true, projects: {}, projectOrder: [] });
  });
  afterEach(cleanup);

  it("should initialize a plain folder and go on to the first task", async () => {
    const user = await projectStep(true);
    await user.click(await screen.findByRole("button", { name: p.init.add }));
    expect(added()).toEqual([{ path: "/code/x", init: { message: p.init.messageDefault, ignore_suggested: true } }]);
    expect(await screen.findByRole("heading", { name: t.taskHeading })).toBeDefined();
  });

  it("should add a repository with no initialize fields", async () => {
    const user = await projectStep(false);
    const add = screen.getByRole("button", { name: p.add });
    await waitFor(() => {
      expect(add).toHaveProperty("disabled", false);
    });
    expect(screen.queryByLabelText(p.init.message)).toBeNull();
    await user.click(add);
    expect(added()).toEqual([{ path: "/code/x" }]);
  });
});
