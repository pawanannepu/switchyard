import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MenuButton, MenuHost, contextMenu, type MenuItem } from "./menu.tsx";

function setup(more: Partial<MenuItem> = {}) {
  const picked = vi.fn();
  const item = (id: string, extra: Partial<MenuItem> = {}): MenuItem => ({
    id,
    label: id,
    onSelect: () => {
      picked(id);
    },
    ...extra,
  });
  const items = [
    item("Open", { shortcut: "mod+o" }),
    item("Pause", { disabled: true }),
    item("Mute", more),
    item("Stop"),
  ];
  const view = render(
    <main>
      <MenuButton label="Actions" items={items} />
      <button type="button" onContextMenu={contextMenu("Actions for a card", () => items)}>
        a card
      </button>
      <button type="button" onContextMenu={contextMenu("Nothing", () => [])}>
        nothing
      </button>
      <MenuHost />
    </main>,
  );
  return { picked, user: userEvent.setup(), ...view };
}

describe("a menu", () => {
  afterEach(cleanup);

  it("should work with the keyboard alone, and give focus back", async () => {
    const { picked, user, container } = setup();
    const button = screen.getByRole("button", { name: "Actions" });
    button.focus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("menu", { name: "Actions" })).toBeDefined();
    expect(document.activeElement?.textContent).toContain("Open");
    expect((await axe.run(container, { rules: { "color-contrast": { enabled: false } } })).violations).toEqual([]);
    // Past the one that can't be chosen now.
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement?.textContent).toBe("Mute");
    await user.keyboard("{ArrowDown}{Enter}");
    expect(picked.mock.calls).toEqual([["Stop"]]);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("should close with Escape and choose nothing", async () => {
    const { picked, user } = setup();
    await user.click(screen.getByRole("button", { name: "Actions" }));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(picked).not.toHaveBeenCalled();
  });

  it("should open with a right click, and close when you press elsewhere", async () => {
    const { user } = setup();
    await user.pointer({ keys: "[MouseRight]", target: screen.getByRole("button", { name: "a card" }) });
    expect(screen.getByRole("menu", { name: "Actions for a card" })).toBeDefined();
    act(() => {
      document.body.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    });
    expect(screen.queryByRole("menu")).toBeNull();
    await user.pointer({ keys: "[MouseRight]", target: screen.getByRole("button", { name: "nothing" }) });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("should say what is on, and which key does the same", async () => {
    const { user } = setup({ checked: true });
    await user.click(screen.getByRole("button", { name: "Actions" }));
    expect(screen.getByRole("menuitemcheckbox", { name: "Mute" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("menuitem", { name: "Open" }).getAttribute("aria-keyshortcuts")).toMatch(/\+O$/);
  });
});
