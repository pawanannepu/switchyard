import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../strings.ts";
import { Broken, NotFound } from "./Broken.tsx";

vi.mock("../log.ts", () => ({ log: { error: vi.fn(), warn: vi.fn(), info: vi.fn() } }));

const s = strings.ui.broken;
let broken = true;

function App() {
  const root = createRootRoute();
  const route = (path: string, component: () => React.ReactNode) =>
    createRoute({ getParentRoute: () => root, path, component });
  const router = createRouter({
    routeTree: root.addChildren([
      route("/", () => <p>the board</p>),
      route("/bad", () => {
        if (broken) throw new Error("agents is undefined");
        return <p>fine again</p>;
      }),
    ]),
    history: createMemoryHistory({ initialEntries: ["/bad"] }),
    defaultErrorComponent: Broken,
    defaultNotFoundComponent: NotFound,
  });
  return { router, view: <RouterProvider router={router as never} /> };
}

describe("a screen that breaks", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("should say what broke, and draw it again when asked", async () => {
    // React reports what a boundary caught.
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    broken = true;
    render(App().view);
    expect(await screen.findByText("agents is undefined")).toBeDefined();
    broken = false;
    await userEvent.click(screen.getByRole("button", { name: s.again }));
    expect(await screen.findByText("fine again")).toBeDefined();
  });

  it("should lead back to the board from a place that isn't there", async () => {
    const { router, view } = App();
    broken = false;
    render(view);
    await screen.findByText("fine again");
    await router.navigate({ to: "/gone" as never });
    await userEvent.click(await screen.findByRole("button", { name: s.toBoard }));
    expect(await screen.findByText("the board")).toBeDefined();
  });
});
