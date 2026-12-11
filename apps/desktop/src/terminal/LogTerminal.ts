import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { decodeBase64, type EngineClient } from "@switchyard/protocol";
import { terminalTheme } from "./RunTerminal.ts";

/** Show at most this much of an ended run's saved output. */
const MAX_REPLAY = 4 * 1024 * 1024;

/** A read only terminal showing an ended run's saved output (`run.log_read`). */
export class LogTerminal {
  readonly term: Terminal;
  private readonly fit = new FitAddon();
  private disposed = false;

  constructor(
    private readonly client: EngineClient,
    readonly runId: string,
    host: HTMLElement,
  ) {
    this.term = new Terminal({
      fontSize: 12,
      scrollback: 10000,
      cursorBlink: false,
      disableStdin: true,
      fontFamily: "ui-monospace, 'SF Mono', SFMono-Regular, Menlo, monospace",
      theme: terminalTheme(),
    });
    this.term.loadAddon(this.fit);
    this.term.open(host);
    this.fitNow();
  }

  fitNow(): void {
    try {
      this.fit.fit();
    } catch {
      // Hidden hosts have no size.
    }
  }

  /** Read the log page by page and draw it. Rejects when it is gone. */
  async load(logBytes: number): Promise<void> {
    let offset = Math.max(0, logBytes - MAX_REPLAY);
    for (;;) {
      const page = await this.client.call("run.log_read", { run_id: this.runId, offset });
      if (this.disposed) return;
      const bytes = decodeBase64(page.data_b64);
      if (bytes.length > 0) this.term.write(bytes);
      offset += bytes.length;
      if (page.eof || bytes.length === 0) return;
    }
  }

  dispose(): void {
    this.disposed = true;
    this.term.dispose();
  }
}
