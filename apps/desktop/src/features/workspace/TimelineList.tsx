// Timeline items on the screen, as text, never as markup.

import { Fragment, useState, type ReactNode } from "react";
import { formatDay, formatDuration, formatTime } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { AgentTile, Icon, StatusMark } from "../../ui/index.ts";
import type { TimelineItem } from "./timeline.ts";

const t = strings.work.activity;

/** Longer than this, a message starts folded. */
const LONG = 900;

function Said({ text }: { text: string }) {
  const long = text.length > LONG || text.split("\n").length > 14;
  const [folded, setFolded] = useState(long);
  return (
    <>
      <div className="sy-timeline-said" data-folded={folded}>
        {text}
      </div>
      {long && (
        <button
          type="button"
          className="sy-link-button"
          aria-expanded={!folded}
          onClick={() => {
            setFolded(!folded);
          }}
        >
          {folded ? t.more : t.less}
        </button>
      )}
    </>
  );
}

function body(item: TimelineItem): { sign: ReactNode; says: ReactNode } {
  switch (item.kind) {
    case "you":
      return { sign: <Icon.Comment size={14} />, says: <Said text={item.text} /> };
    case "agent":
    case "system":
      return { sign: null, says: <Said text={item.text} /> };
    case "command":
      return {
        sign: <Icon.Terminal size={14} />,
        says: (
          <span>
            <span className="sy-muted">{t.ran}</span> <code>{item.command}</code>
            {item.exitCode !== null && item.exitCode !== 0 && <span className="sy-del"> {t.exit(item.exitCode)}</span>}
          </span>
        ),
      };
    case "files":
      return {
        sign: <Icon.Diff size={14} />,
        says: (
          <>
            <span className="sy-muted">{t.files(item.files.length)}</span>
            <ul className="sy-timeline-files">
              {item.files.map((f) => (
                <li key={f.path}>
                  <code>{f.path}</code> <span className="sy-faint sy-small">{t.changes[f.change]}</span>
                </li>
              ))}
            </ul>
          </>
        ),
      };
    case "request": {
      const { outcome, decidedAt } = item;
      const tone = outcome === "approved" ? "sy-add" : outcome === "denied" ? "sy-del" : "sy-faint";
      return {
        sign: <StatusMark status={item.asks === "question" ? "needs_answer" : "needs_approval"} />,
        says: (
          <>
            <span>
              <span className="sy-muted">{t.asked[item.asks]}</span>{" "}
              {item.asks !== "trust" && <code>{item.summary}</code>}
            </span>
            <div className="sy-small">
              <span className={tone}>{t.outcome[outcome]}</span>
              {decidedAt !== null && <span className="sy-faint"> {t.after(formatDuration(decidedAt - item.at))}</span>}
              {item.message && <span> · {strings.approvals.said(item.message)}</span>}
            </div>
          </>
        ),
      };
    }
    case "started":
      return {
        sign: <Icon.Play size={13} />,
        says: <span className="sy-muted">{item.resumed ? t.resumed : t.started}</span>,
      };
    case "script": {
      const { name, setup, how, exitCode, why } = item;
      const ran = setup ? t.setupScript : how === "running" ? t.runningScript : t.ranScript;
      return {
        sign: <StatusMark status={how} />,
        says: (
          <>
            <span className="sy-muted">
              {ran}
              {name && (
                <>
                  {" "}
                  <code>{name}</code>
                </>
              )}
              {how !== "running" && ` · ${t.ended[how]}`}
              {exitCode !== null && exitCode !== 0 && ` · ${t.exit(exitCode)}`}
            </span>
            {why && how === "failed" && <div className="sy-del">{why}</div>}
          </>
        ),
      };
    }
    case "ended":
      return {
        sign: <StatusMark status={item.how} />,
        says: (
          <>
            <span className="sy-muted">
              {item.limit ? t.limit : t.ended[item.how]}
              {item.exitCode !== null && item.exitCode !== 0 && ` · ${t.exit(item.exitCode)}`}
            </span>
            {item.why && <div className={item.how === "failed" ? "sy-del" : "sy-muted"}>{item.why}</div>}
          </>
        ),
      };
    case "created":
      return { sign: <Icon.Branch size={14} />, says: <span className="sy-muted">{t.created(item.branch)}</span> };
    case "merged":
    case "discarded":
      return { sign: <StatusMark status={item.kind} />, says: <span className="sy-muted">{t[item.kind]}</span> };
  }
}

/** Items top to bottom, oldest first. `agent` is who speaks when it isn't you. */
export function Timeline({ items, agent }: { items: readonly TimelineItem[]; agent: { id: string; name: string } }) {
  // Today needs no heading while there is nothing older.
  const [now] = useState(Date.now);
  return (
    <ol className="sy-timeline" aria-label={t.list}>
      {items.map((item, i) => {
        const { sign, says } = body(item);
        const before = items[i - 1];
        const day = formatDay(item.at);
        return (
          <Fragment key={item.id}>
            {day !== formatDay(before?.at ?? now) && <li className="sy-timeline-day">{day}</li>}
            <li className="sy-timeline-item" data-kind={item.kind}>
              <span className="sy-timeline-sign">
                {sign ?? (item.kind === "agent" ? <AgentTile {...agent} /> : <Icon.Info size={14} />)}
              </span>
              <div className="sy-timeline-body">
                <span className="sy-visually-hidden">
                  {item.kind === "you" ? t.you : item.kind === "agent" ? agent.name : ""}
                </span>
                {says}
              </div>
              <time className="sy-timeline-time" dateTime={new Date(item.at).toISOString()}>
                {formatTime(item.at)}
              </time>
            </li>
          </Fragment>
        );
      })}
    </ol>
  );
}
