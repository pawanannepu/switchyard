// What an agent asks for, read from an approval's detail. Agents supply that
// JSON, so every field is checked here and nothing else touches the raw shape.

import type { Approval } from "@switchyard/protocol";

/** One answer a question offers. */
export interface AskOption {
  label: string;
  description: string;
}

/** One question. */
export interface AskQuestion {
  question: string;
  header: string;
  options: AskOption[];
  multiple: boolean;
  /** An answer of your own is fine too. */
  custom: boolean;
}

/** The part that differs per kind. */
export type AskBody =
  | { kind: "command"; command: string; cwd: string | null }
  | { kind: "file_edit"; path: string; diff: string | null }
  | { kind: "fetch"; url: string }
  | { kind: "question"; questions: AskQuestion[] }
  | { kind: "plan"; plan: string }
  | { kind: "folder" | "trust"; path: string }
  | { kind: "mcp_tool" | "other"; tool: string; server: string | null; input: string | null };

/** A request, ready to show. */
export interface Ask {
  /** Why the agent asks, in its own words. */
  reason: string | null;
  /** What "always allow" would cover; `null` when it can't be always. */
  always: string | null;
  body: AskBody;
}

type Fields = Record<string, unknown>;

function fields(v: unknown): Fields {
  return typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Fields) : {};
}

function text(v: unknown): string | null {
  return typeof v === "string" && v.trim() !== "" ? v : null;
}

function list(v: unknown): unknown[] {
  return Array.isArray(v) ? v : [];
}

function question(v: unknown): AskQuestion {
  const q = fields(v);
  const options = list(q.options)
    .map(fields)
    .map((o) => ({ label: text(o.label) ?? "", description: text(o.description) ?? "" }))
    .filter((o) => o.label !== "");
  return {
    question: text(q.question) ?? "",
    header: text(q.header) ?? "",
    options,
    multiple: q.multiple === true,
    // With nothing to pick, typing is the only way to answer.
    custom: q.custom === true || options.length === 0,
  };
}

function body(approval: Approval, d: Fields): AskBody {
  const { kind, summary } = approval;
  switch (kind) {
    case "command":
      return { kind, command: text(d.command) ?? summary, cwd: text(d.cwd) };
    case "file_edit":
      return { kind, path: text(d.path) ?? summary, diff: text(d.diff) };
    case "fetch":
      return { kind, url: text(d.url) ?? summary };
    case "question":
      return { kind, questions: list(d.questions).map(question) };
    case "plan":
      return { kind, plan: text(d.plan) ?? summary };
    case "folder":
    case "trust":
      return { kind, path: text(d.path) ?? summary };
    case "mcp_tool":
    case "other":
      return {
        kind,
        tool: text(d.tool) ?? summary,
        server: text(d.server),
        input: d.input === undefined || d.input === null ? null : JSON.stringify(d.input, null, 2),
      };
  }
}

/** Read an approval's detail. */
export function readAsk(approval: Approval): Ask {
  const d = fields(approval.detail);
  return { reason: text(d.reason), always: text(d.always), body: body(approval, d) };
}

/** What you picked and typed for one question. */
export interface Draft {
  picked: string[];
  typed: string;
}

/** The answers to send, or `null` while a question has none. */
export function answersOf(questions: readonly AskQuestion[], drafts: readonly Draft[]): string[][] | null {
  const answers = questions.map((q, i) => {
    const typed = drafts[i]?.typed.trim() ?? "";
    const picked = drafts[i]?.picked ?? [];
    if (typed === "") return picked;
    return q.multiple ? [...picked, typed] : [typed];
  });
  return answers.length > 0 && answers.every((a) => a.length > 0) ? answers : null;
}
