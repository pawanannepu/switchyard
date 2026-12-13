// The message box under an agent's terminal. It always takes your text, and
// says why when the agent can't have it yet (spec 0032; spec 0033).

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Workspace } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { Button, Icon, IconButton, formatShortcut } from "../../ui/index.ts";
import { followUp, interruptWorkspace, isLive, pauseWorkspace } from "./actions.tsx";

const t = strings.work.workspace;
const c = t.compose;
const MAX_HEIGHT = 200;

/** What you wrote and didn't send, by workspace, while the app is open. */
const drafts = new Map<string, string>();

/** What the box says, and why a message can't go out, if it can't. */
export function composerState(ws: Workspace, agent: string): { placeholder: string; blocked: string | null } {
  switch (ws.status) {
    case "needs_approval":
    case "needs_answer":
      return {
        placeholder: c.next(agent),
        blocked: ws.pending_approvals ? c.answerFirst : c.answerThere(agent),
      };
    case "queued":
      return { placeholder: c.next(agent), blocked: c.queued };
    case "preparing":
      return { placeholder: c.next(agent), blocked: c.preparing };
    case "starting":
      return { placeholder: c.next(agent), blocked: c.notReady(agent) };
    case "paused":
      return { placeholder: c.next(agent), blocked: c.paused(agent) };
    case "running":
      return { placeholder: c.queue(agent), blocked: null };
    case "waiting_input":
    case "agent_error":
    case "turn_done":
    case "idle":
    case "finished":
    case "failed":
    case "stopped":
    case "lost":
    case "merged":
    case "discarded":
      if (isLive(ws)) return { placeholder: c.next(agent), blocked: null };
      return { placeholder: ws.latest_run?.resumable ? c.resume(agent) : c.fresh(agent), blocked: null };
  }
}

export function Composer({
  ws,
  agent,
  focusKey,
  onSent,
}: {
  ws: Workspace;
  agent: string;
  /** Changes when the box should take focus. */
  focusKey: number;
  onSent: () => void;
}) {
  const box = useRef<HTMLTextAreaElement>(null);
  const [text, setText] = useState(() => drafts.get(ws.id) ?? "");
  const [sending, setSending] = useState(false);
  const { placeholder, blocked } = composerState(ws, agent);

  // As tall as what is in it.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${String(Math.min(MAX_HEIGHT, el.scrollHeight))}px`;
  }, [text]);

  // Yours to type in as soon as you open a workspace, and again each time you
  // ask for it.
  useEffect(() => {
    box.current?.focus({ preventScroll: true });
  }, [focusKey]);

  const write = (value: string) => {
    setText(value);
    if (value === "") drafts.delete(ws.id);
    else drafts.set(ws.id, value);
  };
  const send = async () => {
    if (text.trim() === "" || sending || blocked !== null) return;
    setSending(true);
    if (await followUp(ws.id, text)) {
      write("");
      onSent();
    }
    setSending(false);
  };

  return (
    <form
      className="sy-composer"
      onSubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      <textarea
        ref={box}
        rows={1}
        name="message"
        aria-label={t.followUp}
        aria-describedby="composer-hint"
        placeholder={placeholder}
        value={text}
        onChange={(e) => {
          write(e.target.value);
        }}
        onKeyDown={(e) => {
          // While composing, Enter picks a word (Japanese, Chinese, accents).
          if (e.key !== "Enter" || e.shiftKey || e.altKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          void send();
        }}
      />
      <div className="sy-composer-row">
        <span id="composer-hint" className="sy-composer-hint" data-blocked={blocked !== null}>
          {blocked ?? c.hint}
        </span>
        <span className="sy-spacer" />
        {ws.status === "running" && isLive(ws) && (
          <Button
            size="sm"
            variant="ghost"
            icon={<Icon.Bolt size={14} />}
            title={`${t.interruptHint} (${formatShortcut("mod+.").join("")})`}
            onClick={() => void interruptWorkspace(ws.id)}
          >
            {t.interrupt}
          </Button>
        )}
        {ws.status === "paused" && (
          <Button size="sm" icon={<Icon.Play size={14} />} onClick={() => void pauseWorkspace(ws.id, false)}>
            {strings.work.lifecycle.unpause}
          </Button>
        )}
        <IconButton
          type="submit"
          size="sm"
          variant="primary"
          className="sy-composer-send"
          label={t.send}
          icon={<Icon.ArrowUp size={14} />}
          disabled={text.trim() === "" || sending || blocked !== null}
        />
      </div>
    </form>
  );
}
