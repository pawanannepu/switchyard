// How a status looks everywhere (spec 0033): a sign with a shape of its own,
// so color is never the only difference, and its name.

import type { ReactNode } from "react";
import { strings } from "../strings.ts";

/** Every status the UI shows for a run, workspace or task. */
export type StatusKey = keyof typeof strings.ui.status;

/** What a status means for you, as a color. */
export type Tone = "running" | "waiting" | "finished" | "failed" | "neutral" | "merged";

const Disc = () => <circle cx="8" cy="8" r="6.75" fill="currentColor" />;
const Ring = () => <circle cx="8" cy="8" r="5.9" fill="none" stroke="currentColor" strokeWidth="1.7" />;
const Octagon = () => <path d="M5.2 1.25h5.6l3.95 3.95v5.6l-3.95 3.95H5.2L1.25 10.8V5.2z" fill="currentColor" />;
const Cut = ({ d }: { d: string }) => (
  <path d={d} className="sy-mark-cut" fill="none" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
);
const Line = ({ d }: { d: string }) => (
  <path d={d} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
);
const CHECK = "M5 8.3l2.1 2.1L11.1 6";

const SIGNS: Record<StatusKey, { tone: Tone; sign: ReactNode }> = {
  needs_approval: {
    tone: "waiting",
    sign: (
      <>
        <Disc />
        <Cut d="M8 4.5v4.2M8 11.4v.01" />
      </>
    ),
  },
  needs_answer: {
    tone: "waiting",
    sign: (
      <>
        <Disc />
        <Cut d="M6.1 6.2a1.95 1.95 0 113 1.65C8.4 8.3 8 8.65 8 9.3M8 11.6v.01" />
      </>
    ),
  },
  waiting_input: {
    tone: "waiting",
    sign: (
      <>
        <Disc />
        <Cut d="M4.9 8h.01M8 8h.01M11.1 8h.01" />
      </>
    ),
  },
  agent_error: {
    tone: "failed",
    sign: (
      <>
        <Octagon />
        <Cut d="M5.7 5.7l4.6 4.6M10.3 5.7l-4.6 4.6" />
      </>
    ),
  },
  failed: {
    tone: "failed",
    sign: (
      <>
        <Octagon />
        <Cut d="M5.7 5.7l4.6 4.6M10.3 5.7l-4.6 4.6" />
      </>
    ),
  },
  lost: {
    tone: "waiting",
    sign: (
      <>
        <Octagon />
        <path d="M9.1 3.4L4.9 8.7h2.7l-.8 3.9 4.3-5.4H8.4z" className="sy-mark-cut" data-fill="true" />
      </>
    ),
  },
  running: {
    tone: "running",
    sign: (
      <>
        <circle cx="8" cy="8" r="5.9" fill="none" stroke="currentColor" strokeWidth="1.9" opacity="0.28" />
        <path
          d="M8 2.1A5.9 5.9 0 0113.9 8"
          className="sy-mark-turn"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
        />
      </>
    ),
  },
  starting: {
    tone: "running",
    sign: (
      <circle
        cx="8"
        cy="8"
        r="5.9"
        className="sy-mark-turn"
        data-slow="true"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeDasharray="3.4 2.78"
      />
    ),
  },
  preparing: {
    tone: "running",
    sign: (
      <circle
        cx="8"
        cy="8"
        r="5.9"
        className="sy-mark-turn"
        data-slow="true"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeDasharray="3.4 2.78"
      />
    ),
  },
  queued: {
    tone: "neutral",
    sign: (
      <circle
        cx="8"
        cy="8"
        r="5.9"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeDasharray="0.01 3.7"
      />
    ),
  },
  paused: {
    tone: "neutral",
    sign: (
      <>
        <Disc />
        <Cut d="M6.2 5.6v4.8M9.8 5.6v4.8" />
      </>
    ),
  },
  turn_done: {
    tone: "finished",
    sign: (
      <>
        <Disc />
        <Cut d={CHECK} />
      </>
    ),
  },
  finished: {
    tone: "finished",
    sign: (
      <>
        <Ring />
        <Line d={CHECK} />
      </>
    ),
  },
  stopped: {
    tone: "neutral",
    sign: (
      <>
        <Ring />
        <rect x="5.9" y="5.9" width="4.2" height="4.2" rx="0.8" fill="currentColor" />
      </>
    ),
  },
  idle: { tone: "neutral", sign: <Ring /> },
  merged: {
    tone: "merged",
    sign: (
      <>
        <Disc />
        <Cut d="M5.6 4.6v6.8M5.6 5.4c.3 2.5 2.2 3.5 5 3.5" />
      </>
    ),
  },
  discarded: {
    tone: "neutral",
    sign: (
      <>
        <Ring />
        <Line d="M4.3 11.7l7.4-7.4" />
      </>
    ),
  },
};

/** The tone for a status, for custom markers. */
export function statusTone(status: StatusKey): Tone {
  return SIGNS[status].tone;
}

/** A status as its sign alone. Give it a label where its name isn't next to it. */
export function StatusMark({ status, size = 14, label }: { status: StatusKey; size?: number; label?: string }) {
  const { tone, sign } = SIGNS[status];
  return (
    <svg
      className="sy-mark"
      data-tone={tone}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true, focusable: false })}
    >
      {label && <title>{label}</title>}
      {sign}
    </svg>
  );
}

/** A status as its sign and its name. */
export function StatusBadge({ status, label }: { status: StatusKey; label?: string }) {
  return (
    <span className="sy-status" data-tone={statusTone(status)}>
      <StatusMark status={status} />
      {label ?? strings.ui.status[status]}
    </span>
  );
}
