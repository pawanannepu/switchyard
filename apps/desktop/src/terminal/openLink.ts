// Opening a link an agent printed (spec 0032, AC-11).

import { openExternal } from "../engine/host.ts";
import { strings } from "../strings.ts";
import { confirm } from "../ui/Dialog.tsx";
import type { TerminalLink } from "./RunTerminal.ts";
import { namesAnotherSite, webAddress } from "./links.ts";

const t = strings.terminal;

/** Open a link in the browser, asking first when it reads as another site. */
export async function openLink({ address, shown }: TerminalLink): Promise<void> {
  const url = webAddress(address);
  if (!url) return;
  if (namesAnotherSite(shown, address)) {
    const body = t.linkBody(shown, url.host);
    const answer = await confirm({ title: t.linkTitle, body, confirmLabel: t.linkOpen });
    if (!answer) return;
  }
  openExternal(url.href);
}
