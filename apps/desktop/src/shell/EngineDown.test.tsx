// What the app says while it has no engine (spec 0001; spec 0033).

import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HostConnection } from "@switchyard/protocol";
import { useEngineStore } from "../engine/store.ts";
import { strings } from "../strings.ts";
import { EngineBanner, EngineDown } from "./EngineDown.tsx";

const host = vi.hoisted(() => ({ canRestartEngine: true, restartEngine: vi.fn(() => Promise.resolve()) }));
vi.mock("../engine/client.ts", () => ({ engine: { call: vi.fn(), on: () => () => undefined }, ...host }));

const c = strings.connection;
const connection = (state: HostConnection["state"], message?: string) => {
  act(() => {
    useEngineStore.setState({ connection: { state, ...(message ? { message } : {}) } });
  });
};

const wait = (ms: number) => {
  act(() => {
    vi.advanceTimersByTime(ms);
  });
};

describe("without an engine", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    connection("connected");
  });
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("should say nothing about a short break", () => {
    const { container } = render(<EngineBanner />);
    connection("connecting");
    wait(1000);
    expect(container.textContent).toBe("");
    wait(1000);
    expect(container.textContent).toContain(c.connecting);
    connection("connected");
    expect(container.textContent).toBe("");
  });

  it("should offer to start it again when it stopped or failed", () => {
    render(<EngineDown />);
    connection("stopped");
    screen.getByRole("button", { name: c.start }).click();
    expect(host.restartEngine).toHaveBeenCalledOnce();
    connection("failed", "the database is locked");
    expect(screen.getByRole("button", { name: c.retry })).toBeDefined();
    expect(screen.getByText(/the database is locked/)).toBeDefined();
  });

  it("should not offer a restart that can't help", () => {
    render(<EngineDown />);
    connection("incompatible", "Update the app");
    expect(screen.getByText(c.incompatible)).toBeDefined();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
