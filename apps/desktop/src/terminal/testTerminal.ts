// A real terminal for tests, with something written in it.

import { Terminal } from "@xterm/xterm";

export async function terminalWith(text: string, cols = 40, rows = 10): Promise<Terminal> {
  const term = new Terminal({ cols, rows, scrollback: 1000, allowProposedApi: true });
  await new Promise<void>((done) => {
    term.write(text.replaceAll("\n", "\r\n"), done);
  });
  return term;
}
