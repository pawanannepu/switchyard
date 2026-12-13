// What a card lets you do without opening it (spec 0033). Only a request you
// can read in full here can be answered here; the rest say "Review".

import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import type { Approval, Workspace } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { Button, toast } from "../../ui/index.ts";
import { readAsk, type Ask } from "../approvals/ask.ts";
import { respond, type Answer } from "../approvals/store.ts";
import { errorText, hasCode } from "../work/errors.ts";
import { followUp, isLive, mergeWorkspace } from "../workspace/actions.tsx";
import { restartWorkspace, resumeWorkspace } from "../workspace/resume.tsx";

const t = strings.work.board;
const a = strings.approvals;

/** Longer than this, a command may not fit the card. */
const SHORT = 130;
const FEW = 3;

/** The choices of a question that can be answered with one click. */
export function oneClickChoices(ask: Ask): { labels: string[]; custom: boolean } | null {
  if (ask.body.kind !== "question") return null;
  const [question, ...others] = ask.body.questions;
  if (!question || others.length > 0 || question.multiple) return null;
  const labels = question.options.map((o) => o.label);
  if (labels.length === 0 || labels.length > FEW || labels.some((l) => l.length > 24)) return null;
  return { labels, custom: question.custom };
}

/** Whether the card shows all there is to know about a request. */
export function readsInFull({ body }: Ask): boolean {
  switch (body.kind) {
    case "command":
      return body.command.length <= SHORT && !body.command.includes("\n");
    case "fetch":
      return body.url.length <= SHORT;
    case "folder":
    case "trust":
      return true;
    case "question":
    case "file_edit":
    case "plan":
    case "mcp_tool":
    case "other":
      return false;
  }
}

function RequestActions({ approval, onOpen }: { approval: Approval; onOpen: () => void }) {
  const [busy, setBusy] = useState(false);
  const ask = readAsk(approval);
  const choices = oneClickChoices(ask);
  const send = (answer: Answer, done: string) => {
    setBusy(true);
    respond(approval.id, answer)
      .then(() => toast(done, "success"))
      .catch((e: unknown) => toast(hasCode(e, "ApprovalNotPending") ? a.already : errorText(e), "danger"))
      .finally(() => {
        setBusy(false);
      });
  };
  if (choices) {
    return (
      <>
        {choices.labels.map((label) => (
          <Button
            key={label}
            size="sm"
            disabled={busy}
            onClick={() => {
              send({ approve: true, answers: [[label]] }, a.answered);
            }}
          >
            {label}
          </Button>
        ))}
        {choices.custom && (
          <Button size="sm" variant="ghost" onClick={onOpen}>
            {t.answerOther}
          </Button>
        )}
      </>
    );
  }
  if (!readsInFull(ask)) {
    return (
      <Button size="sm" variant="primary" onClick={onOpen}>
        {ask.body.kind === "question" ? t.answer : t.review}
      </Button>
    );
  }
  return (
    <>
      <Button
        size="sm"
        variant="primary"
        disabled={busy}
        onClick={() => {
          send({ approve: true }, a.approved);
        }}
      >
        {a.approveKinds[ask.body.kind]}
      </Button>
      <Button
        size="sm"
        disabled={busy}
        onClick={() => {
          send({ approve: false }, a.denied);
        }}
      >
        {a.deny}
      </Button>
      <Button size="sm" variant="ghost" onClick={onOpen}>
        {a.details}
      </Button>
    </>
  );
}

/** The buttons of one card; nothing when there is only opening it. */
export function QuickActions({ ws, approval }: { ws: Workspace; approval: Approval | undefined }) {
  const navigate = useNavigate();
  const open = (tab?: string) =>
    void navigate({
      to: "/workspace/$workspaceId",
      params: { workspaceId: ws.id },
      search: tab === undefined ? {} : { tab },
    });
  if (approval) {
    return (
      <RequestActions
        key={approval.id}
        approval={approval}
        onOpen={() => {
          open();
        }}
      />
    );
  }
  if (ws.state !== "ready") return null;
  if (ws.status === "agent_error" && isLive(ws)) {
    return (
      <Button size="sm" variant="primary" onClick={() => void followUp(ws.id, t.tryAgainPrompt)}>
        {t.tryAgain}
      </Button>
    );
  }
  if ((ws.status === "failed" || ws.status === "lost") && ws.latest_run) {
    return ws.latest_run.resumable ? (
      <Button size="sm" variant="primary" onClick={() => void resumeWorkspace(ws.id)}>
        {strings.work.resume.resume}
      </Button>
    ) : (
      <Button size="sm" variant="primary" onClick={() => void restartWorkspace(ws.id)}>
        {strings.work.resume.restart}
      </Button>
    );
  }
  const over = ["turn_done", "finished", "stopped"].includes(ws.status);
  if (over && ws.changes && ws.changes.files > 0) {
    return (
      <>
        <Button
          size="sm"
          onClick={() => {
            open("changes");
          }}
        >
          {t.reviewChanges}
        </Button>
        <Button size="sm" onClick={() => void mergeWorkspace(ws.id)}>
          {strings.work.workspace.merge}
        </Button>
      </>
    );
  }
  return null;
}
