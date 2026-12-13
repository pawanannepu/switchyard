import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import { LIMITS, decodeBase64, encodeBase64, type EngineClient, type RunOutput } from "@switchyard/protocol";
import { copyText } from "../ui/clipboard.ts";
import { IS_MAC } from "../ui/keymap.ts";
import { isCopy, keySequence } from "./keys.ts";
import { linksOn, shownIn } from "./links.ts";
import { characterWidth, terminalLook } from "./look.ts";
import { lastUsedRow, widestLine } from "./text.ts";

/** More than this many resyncs inside the window pauses the stream instead of looping. */
const RESYNC_LIMIT = 3;
const RESYNC_WINDOW_MS = 10_000;
/** An agent draws everything again for each new size, so a drag counts once it rests. */
const FIT_DELAY_MS = 100;
/** A preview follows a resize once it rests, for the same reason. */
const FOLLOW_DELAY_MS = 120;
/** Nothing is drawn smaller than this, however wide the terminal is. */
const MIN_FONT = 5;
const DEFAULT_FONT = 12;

/**
 * - `attaching`: on its way to the live output
 * - `live`: showing it
 * - `paused`: it came too fast; `resume` goes on
 * - `ended`: what an ended run showed last
 */
export type StreamState = "attaching" | "live" | "paused" | "ended";

/**
 * - `full`: yours. It fills its host, and the run draws in that size.
 * - `preview`: someone else's, made to fit. It never changes the run's size.
 */
export type TerminalMode = "full" | "preview";

/** A terminal's size in character cells. */
export interface TerminalSize {
  cols: number;
  rows: number;
}

/** A link someone clicked. `shown` is what the terminal said about it. */
export interface TerminalLink {
  address: string;
  shown: string;
}

export interface RunTerminalOptions {
  mode?: TerminalMode;
  fontSize?: number;
  scrollback?: number;
  /** Names the terminal for a screen reader. */
  label?: string;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const same = (a: TerminalSize, b: TerminalSize) => a.cols === b.cols && a.rows === b.rows;

/**
 * One run's terminal. Bytes go straight from the transport into xterm.js,
 * never through React state.
 *
 * The engine keeps the real terminal. `run.attach` returns bytes that draw it
 * on an empty one of the same size, and every live chunk carries its starting
 * offset: what is below the cursor was drawn already, so there is never a gap
 * or a duplicate. A program's output only makes sense in the size it was
 * written for, so everything is drawn in the run's own size, and only then
 * does a `full` terminal take its host's.
 */
export class RunTerminal {
  readonly term: Terminal;
  bytesDrawn = 0;

  onStateChange?: (state: StreamState) => void;
  /** You scrolled up (`false`) or are back at the newest line (`true`). */
  onFollowing?: (following: boolean) => void;
  onLink?: (link: TerminalLink) => void;
  /** The address under the mouse. */
  onHover?: (address: string | null) => void;
  onProbe?: (latencyMs: number) => void;

  private readonly fitAddon = new FitAddon();
  private readonly mode: TerminalMode;
  private readonly fontSize: number;
  private state: StreamState = "attaching";
  private disposed = false;
  /** The attach under way; an answer to an older one is dropped. */
  private attempt = 0;
  private cursor = 0;
  private early: RunOutput[] = [];
  private resyncs: number[] = [];
  /** Sizes this terminal asked for and hasn't heard back about. */
  private asked: TerminalSize[] = [];
  private following = true;
  /** The columns an ended run's lines need. */
  private needs = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private frame = 0;
  private readonly probes = new Map<string, number>();

  constructor(
    private readonly client: EngineClient,
    readonly runId: string,
    private readonly host: HTMLElement,
    options: RunTerminalOptions = {},
  ) {
    this.mode = options.mode ?? "full";
    this.fontSize = options.fontSize ?? DEFAULT_FONT;
    const term = new Terminal({
      ...terminalLook(),
      fontSize: this.fontSize,
      scrollback: this.mode === "preview" ? 0 : (options.scrollback ?? 10_000),
      linkHandler: {
        activate: (event, address, range) => {
          this.follow(event, { address, shown: shownIn(term, range) });
        },
        hover: (_, address) => this.onHover?.(address),
        leave: () => this.onHover?.(null),
      },
    });
    this.term = term;
    term.loadAddon(this.fitAddon);
    term.open(host);
    if (options.label) term.textarea?.setAttribute("aria-label", options.label);
    this.drawFast();
    term.onData((data) => {
      this.sendInput(data);
    });
    term.attachCustomKeyEventHandler((event) => this.onKey(event));
    if (this.mode === "preview") {
      // Its scroll belongs to the page. Left alone, xterm.js would send it on
      // as arrow keys, and those answer an agent's questions.
      term.attachCustomWheelEventHandler(() => false);
      term.onWriteParsed(() => {
        this.frame ||= requestAnimationFrame(() => {
          this.frame = 0;
          this.showBottom();
        });
      });
    } else {
      this.watchLinks();
      term.onWriteParsed(() => {
        this.checkFollowing();
      });
      term.onScroll(() => {
        this.checkFollowing();
      });
    }
  }

  /** The state of the stream. */
  get streamState(): StreamState {
    return this.state;
  }

  /** Show the run's live output. Rejects when the run isn't live. */
  async attach(): Promise<void> {
    const attempt = ++this.attempt;
    this.setState("attaching");
    this.early = [];
    const shown = await this.client.call("run.attach", { run_id: this.runId });
    if (this.disposed || attempt !== this.attempt) return;
    const size = { cols: shown.cols ?? this.term.cols, rows: shown.rows ?? this.term.rows };
    this.cursor = shown.end_offset;
    this.asked = [];
    this.setState("live");
    this.draw(size, decodeBase64(shown.replay_b64), () => {
      this.fitNow();
    });
    for (const chunk of this.early.splice(0)) this.handleOutput(chunk);
  }

  /** Show what the run's terminal showed last. Rejects when nothing is left of it. */
  async showEnded(): Promise<void> {
    const attempt = ++this.attempt;
    const shown = await this.client.call("run.screen", { run_id: this.runId });
    if (this.disposed || attempt !== this.attempt) return;
    this.term.options.disableStdin = true;
    this.setState("ended");
    this.draw(shown, decodeBase64(shown.data_b64), () => {
      this.needs = widestLine(this.term);
      this.fitNow();
      this.term.scrollToBottom();
    });
    // Nobody types here any more.
    this.term.write("\x1b[?25l");
  }

  handleOutput(chunk: RunOutput): void {
    if (this.state === "attaching") {
      this.early.push(chunk);
      return;
    }
    if (this.state !== "live") return;
    const bytes = decodeBase64(chunk.data_b64);
    const end = chunk.offset + bytes.length;
    if (end <= this.cursor) return;
    if (chunk.offset > this.cursor) {
      // A gap should be impossible; recover by attaching again.
      this.attachAgain();
      return;
    }
    const fresh = chunk.offset < this.cursor ? bytes.subarray(this.cursor - chunk.offset) : bytes;
    this.cursor = end;
    this.bytesDrawn += fresh.length;

    const hits = this.matchProbes(fresh);
    if (hits.length === 0) {
      this.term.write(fresh);
      return;
    }
    this.term.write(fresh, () => {
      const drawn = performance.now();
      for (const sent of hits) this.onProbe?.(drawn - sent);
    });
  }

  /** The run's terminal has a new size. */
  handleResized(size: TerminalSize): void {
    const ours = this.asked.findIndex((asked) => same(asked, size));
    if (ours >= 0) {
      this.asked.splice(0, ours + 1);
      return;
    }
    if (this.state !== "live" || same(size, this.term)) return;
    // What it drew around the change was for both sizes. Start over from the
    // engine's own picture, and leave the size to whoever set it.
    this.later(FOLLOW_DELAY_MS, () => {
      this.attachAgain();
    });
  }

  handleResync(): void {
    if (this.state === "ended") return;
    const now = performance.now();
    this.resyncs = this.resyncs.filter((t) => now - t < RESYNC_WINDOW_MS);
    this.resyncs.push(now);
    if (this.resyncs.length > RESYNC_LIMIT) {
      this.setState("paused");
      return;
    }
    this.attachAgain();
  }

  /** Go on after `paused`. */
  resume(): void {
    this.resyncs = [];
    this.attachAgain();
  }

  sendInput(data: string): void {
    const bytes = encoder.encode(data);
    for (let i = 0; i < bytes.length; i += LIMITS.max_input_bytes) {
      const part = bytes.subarray(i, i + LIMITS.max_input_bytes);
      void this.client.call("run.input", { run_id: this.runId, data_b64: encodeBase64(part) }).catch(() => {});
    }
  }

  /** Back to the newest line. */
  scrollToLatest(): void {
    this.term.scrollToBottom();
    this.checkFollowing();
  }

  /** Fit the terminal to its host, once its layout rests. */
  fitSoon(): void {
    this.later(FIT_DELAY_MS, () => {
      this.fitNow();
    });
  }

  /** Fit the terminal to its host now. */
  fitNow(): void {
    // A hidden host has no size. It is fitted when it shows.
    if (this.disposed || this.host.clientWidth === 0 || this.host.clientHeight === 0) return;
    if (this.state === "ended") {
      if (this.needs === 0) return;
      // Its lines stay whole: where they are too wide, the letters shrink.
      this.fitFont(this.needs);
      const size = this.fitAddon.proposeDimensions();
      if (size) this.term.resize(Math.max(this.needs, size.cols), size.rows);
      return;
    }
    if (this.mode === "preview") {
      this.fitFont(this.term.cols);
      this.showBottom();
      return;
    }
    const size = this.fitAddon.proposeDimensions();
    if (this.state !== "live" || !size || same(size, this.term)) return;
    this.asked.push(size);
    void this.client.call("run.resize", { run_id: this.runId, ...size }).catch(() => {});
    // What was written before is drawn in the old size first.
    this.term.write("", () => {
      if (!this.disposed) this.term.resize(size.cols, size.rows);
    });
  }

  focus(): void {
    this.term.focus();
  }

  dispose(): void {
    this.disposed = true;
    clearTimeout(this.timer);
    cancelAnimationFrame(this.frame);
    this.term.dispose();
  }

  /** Send a unique marker as input; with an echo run, `onProbe` reports when it is drawn. */
  probe(sequence: number): void {
    const token = `[[p${String(sequence)}]]`;
    this.probes.set(token, performance.now());
    this.sendInput(`${token}\r\n`);
  }

  private setState(state: StreamState): void {
    if (state === this.state) return;
    this.state = state;
    this.onStateChange?.(state);
  }

  private attachAgain(): void {
    // The run ended, or the connection went: whoever shows this hears of it.
    void this.attach().catch(() => {});
  }

  private later(ms: number, run: () => void): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(run, ms);
  }

  /** Start over with a picture, in the size it was made for. */
  private draw(size: TerminalSize, picture: Uint8Array, done: () => void): void {
    // Writes wait in a queue. An empty one's callback runs in its turn, so
    // what is still waiting can't end up on top of the new picture.
    this.term.write("", () => {
      if (this.disposed) return;
      this.term.reset();
      this.term.resize(size.cols, size.rows);
    });
    this.term.write(picture, () => {
      if (!this.disposed) done();
    });
  }

  private drawFast(): void {
    try {
      const webgl = new WebglAddon();
      webgl.onContextLoss(() => {
        webgl.dispose();
      });
      this.term.loadAddon(webgl);
    } catch {
      // The DOM renderer is the fallback.
    }
  }

  /** The largest letters, up to the usual size, with which that many columns fit. */
  private fitFont(cols: number): void {
    const ratio = window.devicePixelRatio || 1;
    const room = this.host.clientWidth - (this.term.options.scrollback === 0 ? 0 : SCROLLBAR);
    // The renderer draws cells in whole pixels, rounded down.
    const cell = Math.max(1, Math.floor((room * ratio) / cols));
    const fitted = (cell + 0.01) / ratio / characterWidth();
    const size = Math.max(MIN_FONT, Math.min(this.fontSize, fitted));
    if (this.term.options.fontSize !== size) this.term.options.fontSize = size;
  }

  /** A preview too tall for its host shows the last rows with something in them. */
  private showBottom(): void {
    const screen = this.term.element?.querySelector<HTMLElement>(".xterm-screen");
    if (this.disposed || !this.term.element || !screen || screen.clientHeight === 0) return;
    const row = screen.clientHeight / this.term.rows;
    const over = (lastUsedRow(this.term) + 1) * row - this.host.clientHeight;
    const hidden = Math.max(0, Math.ceil(over / row)) * row;
    this.term.element.style.transform = hidden > 0 ? `translateY(${String(-hidden)}px)` : "";
  }

  private checkFollowing(): void {
    const { viewportY, baseY } = this.term.buffer.active;
    const following = viewportY >= baseY;
    if (following === this.following) return;
    this.following = following;
    this.onFollowing?.(following);
  }

  private onKey(event: KeyboardEvent): boolean {
    if (isCopy(event) && this.term.hasSelection()) {
      if (event.type === "keydown") {
        event.preventDefault();
        void copyText(this.term.getSelection()).catch(() => {});
      }
      return false;
    }
    const keys = keySequence(event);
    if (keys === null) return true;
    if (event.type === "keydown") {
      event.preventDefault();
      if (this.state !== "ended") this.sendInput(keys);
    }
    return false;
  }

  private watchLinks(): void {
    this.term.registerLinkProvider({
      provideLinks: (row, answer) => {
        const found = linksOn(this.term, row - 1).map(({ text, range }) => ({
          text,
          range,
          activate: (event: MouseEvent) => {
            this.follow(event, { address: text, shown: text });
          },
          hover: () => this.onHover?.(text),
          leave: () => this.onHover?.(null),
        }));
        answer(found.length > 0 ? found : undefined);
      },
    });
  }

  /** A click alone selects or focuses. With Cmd (or Ctrl), it opens. */
  private follow(event: MouseEvent, link: TerminalLink): void {
    if (IS_MAC ? event.metaKey : event.ctrlKey) this.onLink?.(link);
  }

  private matchProbes(bytes: Uint8Array): number[] {
    if (this.probes.size === 0) return [];
    const text = decoder.decode(bytes);
    const hits: number[] = [];
    for (const [token, sent] of this.probes) {
      if (text.includes(token)) {
        hits.push(sent);
        this.probes.delete(token);
      }
    }
    return hits;
  }
}

/** The room xterm.js leaves for its scroll bar, in pixels. */
const SCROLLBAR = 14;
