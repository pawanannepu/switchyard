// The Agents screen (spec 0016, AC-3; spec 0015, AC-6): detection for every
// agent, and custom CLI agents from JSON configs.

import { useState } from "react";
import type { AgentInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import {
  Banner,
  Button,
  Dialog,
  Icon,
  IconButton,
  StatusBadge,
  TextArea,
  confirm,
  toast,
  toastError,
  useCommands,
} from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";
import { loadAgents, useWorkStore } from "../work/store.ts";

const t = strings.agents;

const TEMPLATE = `{
  "name": "pk",
  "program": "pk",
  "args": ["{prompt}"],
  "prompt": "arg",
  "status": {
    "waiting": ["> "],
    "approval": ["(y/n)"],
    "quiet_ms": 3000
  }
}`;

/** An agent's detection as a status badge. */
export function DetectionBadge({ agent }: { agent: AgentInfo }) {
  const d = agent.detection;
  if (!d) return <StatusBadge status="queued" label={t.notChecked} />;
  if (!d.installed) return <StatusBadge status="failed" label={t.missing} />;
  if (d.signed_in === "no") return <StatusBadge status="waiting_input" label={t.notSignedIn} />;
  if (d.signed_in === "yes") return <StatusBadge status="finished" label={t.signedIn} />;
  return <StatusBadge status="finished" label={t.unknownSignIn} />;
}

/** Run detection again and refresh the store. */
export async function detectAgents(): Promise<void> {
  await engine.call("agent.detect", {});
  await loadAgents();
}

export function DetectionTable() {
  const agents = useWorkStore((s) => s.agents).filter((a) => a.id !== "fake");
  return (
    <table className="sy-table">
      <thead>
        <tr>
          <th scope="col">{t.name}</th>
          <th scope="col">{t.state}</th>
          <th scope="col">{t.version}</th>
          <th scope="col">{t.path}</th>
        </tr>
      </thead>
      <tbody>
        {agents.map((a) => (
          <tr key={a.id}>
            <td>
              <strong>{a.display_name}</strong>
              {a.generic === true && <span className="sy-faint"> · {t.generic}</span>}
              {a.detection?.hint && <div className="sy-field-hint">{a.detection.hint}</div>}
            </td>
            <td>
              <DetectionBadge agent={a} />
            </td>
            <td className="sy-mono sy-tabular">{a.detection?.version ?? ""}</td>
            <td className="sy-mono sy-faint">{a.detection?.path ?? ""}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function DetectionActions() {
  const [busy, setBusy] = useState(false);
  return (
    <div className="sy-row">
      <Button
        icon={<Icon.Restart />}
        disabled={busy}
        onClick={() => {
          setBusy(true);
          detectAgents()
            .catch((e: unknown) => {
              toastError(t.checkAgain, e);
            })
            .finally(() => {
              setBusy(false);
            });
        }}
      >
        {busy ? t.checking : t.checkAgain}
      </Button>
      <Button
        variant="ghost"
        title={t.refreshEnvHint}
        onClick={() => {
          engine
            .call("env.refresh", {})
            .then(() => {
              toast(t.envRefreshed);
              setTimeout(() => void loadAgents(), 3000);
            })
            .catch((e: unknown) => {
              toastError(t.refreshEnv, e);
            });
        }}
      >
        {t.refreshEnv}
      </Button>
    </div>
  );
}

function ConfigEditor({ agentId, initial, onClose }: { agentId: string | null; initial: string; onClose: () => void }) {
  const g = t.generics;
  const [text, setText] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const save = async () => {
    let config: unknown;
    try {
      config = JSON.parse(text);
    } catch (e) {
      setError(g.invalidJson(errorText(e)));
      return;
    }
    try {
      const r = agentId
        ? await engine.call("agent.update", { agent_id: agentId, config: config as never })
        : await engine.call("agent.add", { config: config as never });
      const name =
        typeof (r.config as { name?: unknown }).name === "string" ? (r.config as { name: string }).name : r.agent_id;
      toast(g.saved(name), "success");
      await loadAgents();
      setTimeout(() => void loadAgents(), 3000);
      onClose();
    } catch (e) {
      setError(errorText(e));
    }
  };
  return (
    <Dialog
      title={agentId ? g.edit(agentId) : g.add}
      size="lg"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" onClick={() => void save()}>
            {g.save}
          </Button>
        </>
      }
    >
      <div className="sy-stack">
        <TextArea
          label={g.config}
          hint={g.configHint}
          rows={16}
          className="sy-mono"
          spellCheck={false}
          value={text}
          onChange={(e) => {
            setText(e.target.value);
          }}
        />
        {error && <Banner tone="danger">{error}</Banner>}
      </div>
    </Dialog>
  );
}

function GenericAgents() {
  const g = t.generics;
  const agents = useWorkStore((s) => s.agents).filter((a) => a.generic === true);
  const [editing, setEditing] = useState<{ id: string | null; text: string } | null>(null);

  const open = async (id: string) => {
    try {
      const r = await engine.call("agent.config", { agent_id: id });
      setEditing({ id, text: JSON.stringify(r.config, null, 2) });
    } catch (e) {
      toastError(g.edit(id), e);
    }
  };
  const copy = async (a: AgentInfo) => {
    try {
      const r = await engine.call("agent.config", { agent_id: a.id });
      await navigator.clipboard.writeText(JSON.stringify(r.config, null, 2));
      toast(g.copied);
    } catch (e) {
      toastError(g.copy(a.display_name), e);
    }
  };
  const remove = async (a: AgentInfo) => {
    const ok = await confirm({
      title: g.removeTitle(a.display_name),
      body: g.removeBody,
      confirmLabel: strings.ui.common.remove,
      danger: true,
    });
    if (!ok) return;
    try {
      await engine.call("agent.remove", { agent_id: a.id });
      toast(g.removed(a.display_name));
      await loadAgents();
    } catch (e) {
      toastError(g.remove(a.display_name), e);
    }
  };

  return (
    <section className="sy-stack" aria-labelledby="agents-generic">
      <h2 id="agents-generic">{g.title}</h2>
      <p className="sy-muted">{g.intro}</p>
      {agents.length === 0 ? (
        <p className="sy-faint">{g.none}</p>
      ) : (
        <ul className="sy-listbox" style={{ padding: 0 }}>
          {agents.map((a) => (
            <li
              key={a.id}
              className="sy-row sy-card"
              style={{ padding: "var(--sy-space-2) var(--sy-space-3)", marginBottom: "var(--sy-space-2)" }}
            >
              <strong>{a.display_name}</strong>
              <DetectionBadge agent={a} />
              <span className="sy-spacer" />
              <IconButton label={g.copy(a.display_name)} icon={<Icon.External />} onClick={() => void copy(a)} />
              <IconButton label={g.edit(a.display_name)} icon={<Icon.Editor />} onClick={() => void open(a.id)} />
              <IconButton label={g.remove(a.display_name)} icon={<Icon.Trash />} onClick={() => void remove(a)} />
            </li>
          ))}
        </ul>
      )}
      <div>
        <Button
          icon={<Icon.Plus />}
          onClick={() => {
            setEditing({ id: null, text: TEMPLATE });
          }}
        >
          {g.add}
        </Button>
      </div>
      {editing && (
        <ConfigEditor
          agentId={editing.id}
          initial={editing.text}
          onClose={() => {
            setEditing(null);
          }}
        />
      )}
    </section>
  );
}

export function AgentsScreen() {
  useCommands([{ id: "agents.detect", title: t.checkAgain, group: "view", run: () => void detectAgents() }]);
  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{t.title}</h1>
        <span className="sy-spacer" />
        <DetectionActions />
      </header>
      <div className="sy-screen-body">
        <div className="sy-content sy-stack" style={{ gap: "var(--sy-space-7)" }}>
          <section className="sy-stack">
            <p className="sy-muted">{t.intro}</p>
            <DetectionTable />
          </section>
          <GenericAgents />
        </div>
      </div>
    </div>
  );
}
