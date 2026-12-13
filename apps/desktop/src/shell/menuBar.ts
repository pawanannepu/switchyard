// Keeps the Mac's menu bar in step with the page (spec 0033): it offers what
// the page can do right now, and what you choose there runs here.

import type { HostCommandId } from "@switchyard/protocol";
import { engine } from "../engine/client.ts";
import { showMenu, type MenuItem } from "../engine/host.ts";
import { isDialogOpen, useCommandStore, useModal, type Command } from "../ui/index.ts";

/** Every command the menu bar holds. */
const OFFERED: Record<HostCommandId, true> = {
  "task.new": true,
  "project.add": true,
  "nav.settings": true,
  "terminal.find": true,
  "palette.open": true,
  "help.shortcuts": true,
  "view.sidebar": true,
  "board.view-terminals": true,
  "nav.home": true,
  "nav.inbox": true,
  "nav.history": true,
  "nav.usage": true,
  "nav.agents": true,
  "ws.next": true,
  "ws.previous": true,
  "ws.focus-message": true,
  "ws.focus-terminal": true,
  "ws.interrupt": true,
  "ws.pause": true,
  "ws.stop": true,
  "ws.resume": true,
  "ws.restart": true,
  "ws.open-editor": true,
  "ws.open-terminal": true,
  "ws.merge": true,
  "ws.discard": true,
};

/** What the menu bar can offer now: nothing while a dialog waits for you. */
export function menuItems(commands: ReadonlyMap<string, Command>, dialogOpen: boolean): MenuItem[] {
  if (dialogOpen) return [];
  return (Object.keys(OFFERED) as HostCommandId[]).flatMap((id) => {
    const command = commands.get(id);
    return command ? [{ id, title: command.menuTitle ?? null }] : [];
  });
}

/** Start keeping the menu bar up to date; returns what stops it. */
export function connectMenuBar(): () => void {
  let shown = "";
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Commands register in bursts, one screen at a time.
  const soon = () => {
    timer ??= setTimeout(() => {
      timer = undefined;
      const items = menuItems(useCommandStore.getState().commands, isDialogOpen());
      const next = JSON.stringify(items);
      if (next === shown) return;
      shown = next;
      showMenu(items);
    }, 0);
  };
  const offs = [
    useCommandStore.subscribe(soon),
    useModal.subscribe(soon),
    engine.on("host.command", ({ id }) => {
      if (!isDialogOpen()) useCommandStore.getState().commands.get(id)?.run();
    }),
  ];
  soon();
  return () => {
    clearTimeout(timer);
    for (const off of offs) off();
  };
}
