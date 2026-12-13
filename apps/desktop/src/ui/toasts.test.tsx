// How long a message stays (spec 0033).

import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../strings.ts";
import { Toasts, toast } from "./toasts.tsx";

const later = (ms: number) => {
  act(() => {
    vi.advanceTimersByTime(ms);
  });
};

beforeEach(() => {
  vi.useFakeTimers();
  render(<Toasts />);
});

afterEach(() => {
  later(60_000);
  cleanup();
  vi.useRealTimers();
});

const show = (message: string, tone?: "danger" | "success") => {
  act(() => {
    toast(message, tone);
  });
};

describe("a toast", () => {
  it("leaves by itself", () => {
    show("Merged");
    later(5_900);
    expect(screen.getByText("Merged")).toBeTruthy();
    later(200);
    expect(screen.queryByText("Merged")).toBeNull();
  });

  it("waits while the pointer is over it, then stays a moment longer", () => {
    show("Merged");
    later(5_900);
    const region = screen.getByRole("region", { name: strings.ui.toast.region });
    fireEvent.pointerEnter(region);
    later(30_000);
    expect(screen.getByText("Merged")).toBeTruthy();
    fireEvent.pointerLeave(region);
    later(1_400);
    expect(screen.getByText("Merged")).toBeTruthy();
    later(200);
    expect(screen.queryByText("Merged")).toBeNull();
  });

  it("goes on counting after another one was dismissed under the pointer", () => {
    show("First");
    show("Second");
    fireEvent.pointerEnter(screen.getByRole("region", { name: strings.ui.toast.region }));
    const [dismiss] = screen.getAllByRole("button", { name: strings.ui.common.dismiss });
    fireEvent.click(dismiss as HTMLElement);
    expect(screen.queryByText("First")).toBeNull();
    later(6_100);
    expect(screen.queryByText("Second")).toBeNull();
  });

  it("stays until it is dismissed when something failed", () => {
    show("Merge failed", "danger");
    later(60_000);
    expect(screen.getByText("Merge failed")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: strings.ui.common.dismiss }));
    expect(screen.queryByText("Merge failed")).toBeNull();
  });
});
