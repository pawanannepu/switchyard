import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ErrorCode, RpcError, type ProjectInspectResult } from "@switchyard/protocol";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../../strings.ts";
import { AddProjectDialog } from "./AddProjectDialog.tsx";

const call = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../../engine/client.ts", () => ({ engine: { call, on: () => () => undefined } }));
vi.mock("@tanstack/react-router", () => ({ useNavigate: () => () => Promise.resolve() }));

const t = strings.work.projects;
const plain: ProjectInspectResult = {
  path: "/code/plain",
  base_branch: "trunk",
  init: {
    existing_repo: false,
    files: 12,
    ignores: [
      { pattern: "node_modules/", files: 8 },
      { pattern: ".env", files: 1 },
    ],
    nested_repos: ["other"],
  },
};
const repo: ProjectInspectResult = { path: "/code/repo", base_branch: "develop" };

function answer(inspect: () => Promise<ProjectInspectResult>) {
  call.mockImplementation((method) =>
    method === "project.inspect"
      ? inspect()
      : Promise.resolve({ project: { id: "prj_1", name: "plain", repo_path: "/code/plain", base_branch: "trunk" } }),
  );
}

async function type(path: string) {
  const user = userEvent.setup();
  render(<AddProjectDialog />);
  await user.type(screen.getByLabelText(t.path), path);
  return user;
}

const added = () => call.mock.calls.filter(([m]) => m === "project.add").map(([, p]) => p);

describe("AddProjectDialog", () => {
  beforeEach(() => {
    // jsdom has <dialog> but not its methods; without them the content stays hidden.
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    call.mockReset();
  });
  afterEach(cleanup);

  it("should show no initialize fields before a folder is chosen", () => {
    render(<AddProjectDialog />);
    expect(screen.queryByLabelText(t.init.message)).toBeNull();
    expect(screen.getByRole("button", { name: t.add })).toHaveProperty("disabled", true);
  });

  it("should add a repository as before, with its real base branch and no initialize fields", async () => {
    answer(() => Promise.resolve(repo));
    const user = await type("/code/repo");
    await waitFor(() => {
      expect(screen.getByLabelText(t.baseBranch)).toHaveProperty("placeholder", "develop");
    });
    expect(screen.queryByLabelText(t.init.message)).toBeNull();
    await user.click(screen.getByRole("button", { name: t.add }));
    expect(added()).toEqual([{ path: "/code/repo" }]);
  });

  it("should offer to initialize a plain folder and send the choices", async () => {
    answer(() => Promise.resolve(plain));
    const user = await type("/code/plain");
    const message = await screen.findByLabelText(t.init.message);
    expect(screen.getByText(t.init.explain(3))).toBeDefined();
    expect(screen.getByText(t.init.nested(["other"]))).toBeDefined();
    await user.click(screen.getByRole("checkbox"));
    expect(screen.getByText(t.init.explain(12))).toBeDefined();
    await user.clear(message);
    await user.type(message, "Start");
    await user.click(screen.getByRole("button", { name: t.init.add }));
    expect(added()).toEqual([{ path: "/code/plain", init: { message: "Start", ignore_suggested: false } }]);
  });

  it("should offer only the first commit for a repository that has none", async () => {
    const init = { existing_repo: true, files: 4, ignores: [], nested_repos: [] };
    answer(() => Promise.resolve({ path: "/code/top", base_branch: "main", init }));
    const user = await type("/code/top/sub");
    // The commit covers the whole repository, so it names that, not the subfolder.
    expect(await screen.findByText(t.init.explainEmptyRepo("/code/top", 4))).toBeDefined();
    expect(screen.queryByRole("button", { name: t.init.add })).toBeNull();
    await user.click(screen.getByRole("button", { name: t.init.addEmptyRepo }));
    expect(added()).toEqual([
      { path: "/code/top/sub", init: { message: t.init.messageDefault, ignore_suggested: true } },
    ]);
  });

  it("should drop the fields when the path changes to a repository", async () => {
    answer(() => Promise.resolve(plain));
    const user = await type("/code/plain");
    await screen.findByLabelText(t.init.message);
    answer(() => Promise.resolve(repo));
    await user.type(screen.getByLabelText(t.path), "x");
    expect(screen.queryByLabelText(t.init.message)).toBeNull();
    expect(await screen.findByRole("button", { name: t.add })).toBeDefined();
  });

  it("should say why a folder can't be used and not offer to add it", async () => {
    answer(() => Promise.reject(new RpcError(ErrorCode.NotAGitRepo, "/nope is not a folder")));
    await type("/nope");
    expect((await screen.findByRole("alert")).textContent).toBe("/nope is not a folder");
    expect(screen.getByRole("button", { name: t.add })).toHaveProperty("disabled", true);
  });

  it("should have no axe violations with the initialize fields", async () => {
    answer(() => Promise.resolve(plain));
    await type("/code/plain");
    await screen.findByLabelText(t.init.message);
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => v.id)).toEqual([]);
  });
});
