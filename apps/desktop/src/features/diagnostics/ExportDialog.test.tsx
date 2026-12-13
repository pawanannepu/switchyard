import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../../strings.ts";
import { ExportDialog } from "./ExportDialog.tsx";
import type { DiagnosticsHost, Prepared } from "./host.ts";
import { openExport, useDiagnosticsStore } from "./store.ts";

const t = strings.diagnostics;

function fakeHost(
  overrides: Partial<DiagnosticsHost> = {},
): DiagnosticsHost & { saves: string[][]; discarded: ReturnType<typeof vi.fn> } {
  const saves: string[][] = [];
  const discarded = vi.fn(() => Promise.resolve());
  const host: DiagnosticsHost = {
    takeRequest: () => Promise.resolve(false),
    prepare: (requestId): Promise<Prepared> =>
      Promise.resolve({
        request_id: requestId,
        id: "b1",
        created_at: "2026-11-28T10:15:30Z",
        engine: { included: false, reason: "not running" },
        files: [
          { path: "README.txt", bytes: 900, fixed: true },
          { path: "system.json", bytes: 300, fixed: true },
          { path: "logs/engine.log", bytes: 5000, fixed: false },
        ],
        left_out: [],
        skipped: [],
      }),
    read: (_id, _path, offset) =>
      Promise.resolve(
        offset === 0
          ? { text: "first page\n", next_offset: 11, total_bytes: 22 }
          : { text: "second page", next_offset: null, total_bytes: 22 },
      ),
    save: (_id, exclude) => {
      saves.push(exclude);
      return Promise.resolve("/Users/x/Downloads/b.zip");
    },
    reveal: () => Promise.resolve(),
    discard: discarded,
    onOpen: () => () => undefined,
    ...overrides,
  };
  return Object.assign(host, { saves, discarded });
}

function Harness({ host }: { host: DiagnosticsHost }) {
  const open = useDiagnosticsStore((s) => s.open);
  return (
    <>
      <button
        type="button"
        onClick={(e) => {
          openExport(e.currentTarget);
        }}
      >
        opener
      </button>
      {open && <ExportDialog host={host} />}
    </>
  );
}

async function openDialog(host: DiagnosticsHost) {
  const user = userEvent.setup();
  render(<Harness host={host} />);
  await user.click(screen.getByRole("button", { name: "opener" }));
  await screen.findByRole("checkbox", { name: /logs\/engine\.log/ });
  return user;
}

describe("ExportDialog", () => {
  beforeEach(() => {
    // jsdom has <dialog> but not its methods; without them the content stays hidden.
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    useDiagnosticsStore.setState({ open: false, opener: null, focusTick: 0 });
  });
  afterEach(cleanup);

  it("should be a labelled modal with the masking note and the engine reason", async () => {
    await openDialog(fakeHost());
    expect(screen.getByRole("dialog", { name: t.title })).toBeDefined();
    expect(screen.getByText(t.note)).toBeDefined();
    expect(screen.getByText(t.engineLeftOut("not running"))).toBeDefined();
  });

  it("should keep README and system.json ticked and disabled", async () => {
    await openDialog(fakeHost());
    for (const name of [/README\.txt/, /system\.json/]) {
      const box = screen.getByRole("checkbox", { name });
      expect((box as HTMLInputElement).checked && (box as HTMLInputElement).disabled).toBe(true);
    }
  });

  it("should close on Escape and return focus to the opener", async () => {
    await openDialog(fakeHost());
    // What Escape does to a modal dialog in a browser; e2e covers the focus trap.
    act(() => {
      screen.getByRole("dialog").dispatchEvent(new Event("cancel", { cancelable: true }));
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "opener" }));
  });

  it("should come back to your attention when asked for again", async () => {
    await openDialog(fakeHost());
    const button = screen.getByRole("button", { name: t.save });
    button.focus();
    act(() => {
      openExport();
    });
    expect(document.activeElement).not.toBe(button);
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true);
  });

  it("should show a file's text and load the next page with Show more", async () => {
    const user = await openDialog(fakeHost());
    await user.click(screen.getByRole("button", { name: `${t.view} logs/engine.log` }));
    const viewer = await screen.findByTestId("bundle-viewer");
    expect(viewer.textContent).toBe("first page\n");
    await user.click(screen.getByRole("button", { name: t.showMore }));
    await waitFor(() => {
      expect(viewer.textContent).toBe("first page\nsecond page");
    });
    expect(screen.queryByRole("button", { name: t.showMore })).toBeNull();
  });

  it("should save without an unticked file and offer Show in Finder", async () => {
    const host = fakeHost();
    const user = await openDialog(host);
    await user.click(screen.getByRole("checkbox", { name: /logs\/engine\.log/ }));
    await user.click(screen.getByRole("button", { name: t.save }));
    expect(await screen.findByText(t.saved("/Users/x/Downloads/b.zip"))).toBeDefined();
    expect(host.saves).toEqual([["logs/engine.log"]]);
    expect(screen.getByRole("button", { name: t.showInFinder })).toBeDefined();
  });

  it("should stay open with nothing saved when the save dialog is cancelled", async () => {
    const user = await openDialog(fakeHost({ save: () => Promise.resolve(null) }));
    await user.click(screen.getByRole("button", { name: t.save }));
    expect(screen.getByRole("dialog")).toBeDefined();
    expect(screen.queryByText(t.saved("/Users/x/Downloads/b.zip"))).toBeNull();
  });

  it("should show a write failure and keep the bundle", async () => {
    const user = await openDialog(fakeHost({ save: () => Promise.reject(new Error("write_failed: disk full")) }));
    await user.click(screen.getByRole("button", { name: t.save }));
    expect((await screen.findByRole("alert")).textContent).toBe(t.errors.write_failed("disk full"));
    expect(screen.getByRole("button", { name: t.save })).toHaveProperty("disabled", false);
  });

  it("should discard the bundle when it closes", async () => {
    const host = fakeHost();
    const user = await openDialog(host);
    await user.click(screen.getByRole("button", { name: t.cancel }));
    expect(host.discarded).toHaveBeenCalledWith("b1");
  });

  it("should have no axe violations", async () => {
    const user = await openDialog(fakeHost());
    await user.click(screen.getByRole("button", { name: `${t.view} logs/engine.log` }));
    await screen.findByTestId("bundle-viewer");
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map((v) => v.id)).toEqual([]);
  });
});
