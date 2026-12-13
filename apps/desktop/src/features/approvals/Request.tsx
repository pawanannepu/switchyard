// One request from an agent: what it wants, why, and your answer (spec 0032,
// AC-9 to AC-12). The inbox and the workspace screen show the same thing.

import { useId, useImperativeHandle, useRef, useState, type Ref } from "react";
import type { Approval } from "@switchyard/protocol";
import { strings } from "../../strings.ts";
import { Button, Kbd, toast } from "../../ui/index.ts";
import { errorText, hasCode } from "../work/errors.ts";
import { answersOf, readAsk, type AskBody, type AskQuestion, type Draft } from "./ask.ts";
import { respond } from "./store.ts";

const t = strings.approvals;

function Diff({ diff }: { diff: string }) {
  const kind = (line: string) =>
    line.startsWith("@@") ? "hunk" : line.startsWith("+") ? "add" : line.startsWith("-") ? "del" : "context";
  return (
    <pre className="sy-code sy-request-diff">
      {diff.split("\n").map((line, i) => (
        <span key={i} data-kind={kind(line)}>
          {line || " "}
        </span>
      ))}
    </pre>
  );
}

/** macOS has /tmp and /var twice. */
const plain = (path: string) => path.replace(/^\/private(?=\/)/, "").replace(/\/+$/, "");
const sameFolder = (a: string, b: string | undefined) => b !== undefined && plain(a) === plain(b);

/** What it wants, as text, never as markup. */
function Body({ body, home }: { body: Exclude<AskBody, { kind: "question" }>; home: string | undefined }) {
  switch (body.kind) {
    case "command":
      return (
        <>
          <pre className="sy-code">{body.command}</pre>
          {body.cwd && !sameFolder(body.cwd, home) && <p className="sy-faint sy-small sy-wrap">{t.runsIn(body.cwd)}</p>}
        </>
      );
    case "file_edit":
      return (
        <>
          <p className="sy-mono sy-wrap">{body.path}</p>
          {body.diff && <Diff diff={body.diff} />}
        </>
      );
    case "fetch":
      return <pre className="sy-code">{body.url}</pre>;
    case "plan":
      return <pre className="sy-code sy-request-plan">{body.plan}</pre>;
    case "folder":
    case "trust":
      return <pre className="sy-code">{body.path}</pre>;
    case "mcp_tool":
    case "other":
      return (
        <>
          <p className="sy-mono sy-wrap">{body.server ? t.toolFrom(body.tool, body.server) : body.tool}</p>
          {body.input && <pre className="sy-code">{body.input}</pre>}
        </>
      );
  }
}

function QuestionFields({
  question: q,
  draft,
  onChange,
}: {
  question: AskQuestion;
  draft: Draft;
  onChange: (draft: Draft) => void;
}) {
  const name = useId();
  return (
    <fieldset className="sy-question">
      <legend>{q.question || q.header}</legend>
      {q.options.map((o) => {
        const on = draft.picked.includes(o.label);
        return (
          <label key={o.label} className="sy-question-option" data-on={on}>
            <input
              type={q.multiple ? "checkbox" : "radio"}
              name={name}
              checked={on}
              onChange={() => {
                if (!q.multiple) onChange({ picked: [o.label], typed: "" });
                else if (on) onChange({ ...draft, picked: draft.picked.filter((l) => l !== o.label) });
                else onChange({ ...draft, picked: [...draft.picked, o.label] });
              }}
            />
            <span>
              {o.label}
              {o.description && <span className="sy-faint sy-small sy-question-why">{o.description}</span>}
            </span>
          </label>
        );
      })}
      {q.custom && (
        <input
          className="sy-input"
          aria-label={q.options.length > 0 ? t.ownAnswer : t.yourAnswer}
          placeholder={`${q.options.length > 0 ? t.ownAnswer : t.yourAnswer}…`}
          autoComplete="off"
          value={draft.typed}
          onChange={(e) => {
            const typed = e.target.value;
            onChange({ picked: q.multiple || typed === "" ? draft.picked : [], typed });
          }}
        />
      )}
    </fieldset>
  );
}

/** What the keyboard can do to the request on screen. */
export interface RequestHandle {
  approve: () => void;
  always: () => void;
  deny: () => void;
  focusMessage: () => void;
}

/**
 * Show one request and answer it. Give it `key={approval.id}`, so a half
 * written answer never carries over to the next request.
 */
export function Request({
  approval,
  agent,
  home,
  handle,
  onDone,
}: {
  approval: Approval;
  /** The agent's own worktree, which goes without saying. */
  home: string | undefined;
  /** The agent's name. */
  agent: string;
  /** Given where single keys answer it, which the buttons then show. */
  handle?: Ref<RequestHandle>;
  onDone?: () => void;
}) {
  const ask = readAsk(approval);
  const { body, always } = ask;
  const questions = body.kind === "question" ? body.questions : [];
  const [drafts, setDrafts] = useState<Draft[]>(() => questions.map(() => ({ picked: [], typed: "" })));
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const formRef = useRef<HTMLDivElement>(null);
  const messageRef = useRef<HTMLInputElement>(null);
  const answers = answersOf(questions, drafts);
  const incomplete = body.kind === "question" && answers === null;

  const decide = async (approve: boolean, forever = false) => {
    if (busy) return;
    if (approve && incomplete) {
      formRef.current?.querySelector<HTMLInputElement>(".sy-question input")?.focus();
      return;
    }
    setBusy(true);
    try {
      await respond(approval.id, {
        approve,
        always: forever,
        ...(approve && answers && body.kind === "question" ? { answers } : {}),
        message,
      });
      toast(approve ? (body.kind === "question" ? t.answered : t.approved) : t.denied, "success");
    } catch (e) {
      toast(hasCode(e, "ApprovalNotPending") ? t.already : errorText(e), "danger");
    } finally {
      setBusy(false);
      onDone?.();
    }
  };

  const actions: RequestHandle = {
    approve: () => void decide(true),
    always: () => {
      if (always) void decide(true, true);
    },
    deny: () => void decide(false),
    focusMessage: () => messageRef.current?.focus(),
  };
  useImperativeHandle(handle, () => actions);

  const key = (shortcut: string) => handle !== undefined && <Kbd shortcut={shortcut} decorative />;
  return (
    <div className="sy-request" ref={formRef}>
      {body.kind === "question" ? (
        questions.map((q, i) => (
          <QuestionFields
            key={i}
            question={q}
            draft={drafts[i] ?? { picked: [], typed: "" }}
            onChange={(d) => {
              setDrafts(drafts.map((old, at) => (at === i ? d : old)));
            }}
          />
        ))
      ) : (
        <Body body={body} home={home} />
      )}
      {ask.reason && (
        <p>
          <span className="sy-faint">{t.why}:</span> {ask.reason}
        </p>
      )}
      {body.kind !== "trust" && body.kind !== "question" && (
        <input
          ref={messageRef}
          className="sy-input"
          name="message"
          aria-label={t.message}
          placeholder={t.messageInstead(agent)}
          autoComplete="off"
          value={message}
          onChange={(e) => {
            setMessage(e.target.value);
          }}
        />
      )}
      <div className="sy-request-actions">
        <Button variant="primary" disabled={busy || incomplete} onClick={actions.approve}>
          {t.approveKinds[body.kind]}
          {key("a")}
        </Button>
        {always && (
          <Button title={t.alwaysCovers(always)} disabled={busy} onClick={actions.always}>
            {t.always}
            {key("shift+a")}
          </Button>
        )}
        <Button disabled={busy} onClick={actions.deny}>
          {body.kind === "question" ? t.decline : t.deny}
          {key("d")}
        </Button>
        {always && <span className="sy-faint sy-small sy-request-always">{t.alwaysCovers(always)}</span>}
      </div>
    </div>
  );
}
