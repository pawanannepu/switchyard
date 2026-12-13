import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { SplitPane } from "./SplitPane.tsx";

const pane = (collapsed = false) => (
  <SplitPane
    name="test"
    label="Width"
    initial={300}
    min={200}
    max={400}
    collapsed={collapsed}
    start={<p>side</p>}
    end={<p>main</p>}
  />
);
const width = () => Number(screen.getByRole("separator").getAttribute("aria-valuenow"));
const press = (key: string) => fireEvent.keyDown(screen.getByRole("separator"), { key });

describe("two panes", () => {
  beforeEach(() => {
    localStorage.clear();
  });
  afterEach(cleanup);

  it("should be sized with the arrow keys, within bounds", () => {
    render(pane());
    expect(width()).toBe(300);
    press("ArrowRight");
    expect(width()).toBe(324);
    press("End");
    press("ArrowRight");
    expect(width()).toBe(400);
    press("Home");
    press("ArrowLeft");
    expect(width()).toBe(200);
    fireEvent.doubleClick(screen.getByRole("separator"));
    expect(width()).toBe(300);
  });

  it("should remember their width, and not trust what is remembered", () => {
    const { unmount } = render(pane());
    press("ArrowRight");
    unmount();
    render(pane());
    expect(width()).toBe(324);
    cleanup();
    localStorage.setItem("sy.split.test", "99999");
    render(pane());
    expect(width()).toBe(400);
    cleanup();
    localStorage.setItem("sy.split.test", "wide");
    render(pane());
    expect(width()).toBe(300);
  });

  it("should leave the second pane as it is while the first one is hidden", () => {
    const { rerender } = render(pane());
    const main = screen.getByText("main");
    rerender(pane(true));
    expect(screen.queryByText("side")).toBeNull();
    expect(screen.queryByRole("separator")).toBeNull();
    expect(screen.getByText("main")).toBe(main);
  });
});
