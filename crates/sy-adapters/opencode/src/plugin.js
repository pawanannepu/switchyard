// switchyard's reporter for one OpenCode run (spec 0032). switchyard wrote this
// file for this run only and named it in OPENCODE_CONFIG_CONTENT. It tells the
// engine what the agent does and carries your answers back. Every call goes
// through `sy-signal`; without an answer OpenCode keeps its own prompt.
import { spawn } from "node:child_process";

const ARGV = __ARGV__;
const INBOX = __INBOX__;
/** Longest text sent for one field (the engine takes 256 KiB per call). */
const TEXT = 60_000;
/** Messages and tool calls remembered at once. */
const KEEP = 400;
/** What an edit writes: long, and in its permission request already. */
const WRITTEN = new Set(["content", "newString", "oldString"]);

const cut = (text) => (typeof text === "string" && text.length > TEXT ? `${text.slice(0, TEXT)}\n…` : text);

/** Call the engine. Resolves with its answer, or null when there is none. */
function signal(hook, payload) {
  return new Promise((resolve) => {
    let out = "";
    const [program, ...args] = ARGV.map((arg) => (arg === "@hook@" ? hook : arg));
    const child = spawn(program, args, { stdio: ["pipe", "pipe", "ignore"] });
    child.on("error", () => resolve(null));
    child.stdin.on("error", () => {});
    child.stdout.on("data", (chunk) => {
      out += chunk;
    });
    child.on("close", () => {
      try {
        resolve(out ? JSON.parse(out) : null);
      } catch {
        resolve(null);
      }
    });
    child.stdin.end(JSON.stringify(payload));
  });
}

/** A map that forgets its oldest entries. */
class Recent extends Map {
  set(key, value) {
    if (!this.has(key) && this.size >= KEEP) this.delete(this.keys().next().value);
    return super.set(key, value);
  }
}

export const Switchyard = async ({ client }) => {
  const post = (url, requestID, body) =>
    client._client
      .post({ url, path: { requestID }, body, headers: { "Content-Type": "application/json" } })
      .catch(() => {});

  // Reports go one at a time, in order. Requests that wait for you don't.
  let queue = Promise.resolve();
  const tell = (hook, payload) => {
    queue = queue.then(() => signal(hook, payload));
  };

  /** Sessions a subagent works in: they ask, but don't set the run's status. */
  const children = new Set();
  let session = null;
  let busy = false;
  let error = null;
  /** What each answer of this run took, subagents' included. */
  const answers = new Map();
  const started = Date.now();
  const roles = new Recent();
  const texts = new Recent();
  const tools = new Recent();
  const settled = new Recent();
  let last = "";

  /** All answers together. */
  const used = () => {
    const sum = { cost: 0, tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } } };
    for (const { cost = 0, tokens: t } of answers.values()) {
      sum.cost += cost;
      sum.tokens.input += t.input ?? 0;
      sum.tokens.output += t.output ?? 0;
      sum.tokens.reasoning += t.reasoning ?? 0;
      sum.tokens.cache.read += t.cache?.read ?? 0;
      sum.tokens.cache.write += t.cache?.write ?? 0;
    }
    return sum;
  };

  const open = (id) => {
    if (children.has(id) || id === session) return;
    session = id;
    tell("session", { id });
  };

  /** Ask you, and hand OpenCode the answer unless you gave it there. */
  const ask = async (hook, id, payload, answer) => {
    const reply = await signal(hook, payload);
    if (reply && !settled.has(id)) {
      settled.set(id, "inbox");
      await answer(reply);
    }
  };
  const answered = (id, how) => {
    if (settled.has(id)) return;
    settled.set(id, "terminal");
    tell("settled", { id, how });
  };

  const part = (p) => {
    if (p.type === "text") {
      if (children.has(p.sessionID) || p.synthetic || !p.text) return;
      const role = roles.get(p.messageID);
      if (role === "assistant" && p.time?.end) last = p.text;
      if (role === "user" && texts.get(p.messageID) !== p.text) {
        texts.set(p.messageID, p.text);
        tell("user", { text: cut(p.text) });
      }
      return;
    }
    if (p.type !== "tool") return;
    const { status, input = {}, metadata = {}, title } = p.state;
    const seen = tools.get(p.callID);
    if (status === "pending" || seen?.status === status) return;
    tools.set(p.callID, { status, why: input.description });
    const brief = Object.fromEntries(
      Object.entries(input)
        .filter(([key]) => !WRITTEN.has(key))
        .map(([key, value]) => [key, key === "patchText" ? cut(value) : value]),
    );
    tell("tool", {
      status,
      tool: p.tool,
      input: brief,
      title,
      exit: metadata.exit,
      created: p.tool === "write" && metadata.exists === false,
      files: metadata.files?.map?.((f) => ({ path: f.filePath ?? f.path ?? f.relativePath, type: f.type })),
      error: status === "error" ? cut(String(p.state.error ?? "")) : undefined,
    });
  };

  const handlers = {
    "session.created": ({ info }) => {
      if (info.parentID) children.add(info.id);
      else open(info.id);
    },
    "session.updated": ({ info }) => {
      if (info.parentID) children.add(info.id);
    },
    "session.status": ({ sessionID, status }) => {
      if (children.has(sessionID)) return;
      if (status.type === "idle") {
        if (busy) tell("idle", { text: cut(last), error, usage: used() });
        busy = false;
        error = null;
        last = "";
        return;
      }
      open(sessionID);
      if (status.type === "retry") tell("retry", { message: cut(status.message), attempt: status.attempt });
      else if (!busy) tell("busy", {});
      busy = true;
    },
    "session.error": ({ sessionID, error: e }) => {
      if (sessionID && children.has(sessionID)) return;
      const aborted = e?.name === "MessageAbortedError";
      error = { aborted, message: cut(e?.data?.message || e?.name || "The agent hit an error") };
    },
    "message.updated": ({ info }) => {
      roles.set(info.id, info.role);
      if (info.role === "assistant" && info.tokens && info.time?.created >= started) {
        answers.set(info.id, { cost: info.cost, tokens: info.tokens });
        if (info.time.completed) tell("usage", used());
      }
    },
    "message.part.updated": ({ part: p }) => part(p),
    "todo.updated": ({ sessionID, todos }) => {
      if (children.has(sessionID)) return;
      tell("todos", { todos: todos.slice(0, 50).map((t) => ({ text: cut(t.content), status: t.status })) });
    },
    "permission.asked": (p) => {
      if (!INBOX) return tell("asking", { text: p.metadata?.command ?? p.patterns?.[0] ?? p.permission });
      const metadata = { ...p.metadata };
      if (typeof metadata.diff === "string") metadata.diff = cut(metadata.diff);
      void ask(
        "permission",
        p.id,
        { ...p, metadata, why: tools.get(p.tool?.callID)?.why, subagent: children.has(p.sessionID) },
        (reply) => post("/permission/{requestID}/reply", p.id, reply),
      );
    },
    "permission.replied": ({ requestID, reply }) => answered(requestID, reply === "reject" ? "denied" : "approved"),
    "question.asked": (q) => {
      if (!INBOX) return tell("asking", { text: q.questions?.[0]?.question });
      void ask("question", q.id, { id: q.id, questions: q.questions }, (reply) =>
        reply.answers
          ? post("/question/{requestID}/reply", q.id, { answers: reply.answers })
          : post("/question/{requestID}/reject", q.id, {}),
      );
    },
    "question.replied": ({ requestID }) => answered(requestID, "approved"),
    "question.rejected": ({ requestID }) => answered(requestID, "denied"),
  };

  return {
    event: async ({ event }) => {
      try {
        handlers[event.type]?.(event.properties);
      } catch {
        // A report that can't be made must never disturb the agent.
      }
    },
  };
};
