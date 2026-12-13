// The Agents screen (spec 0016, AC-3; spec 0015, AC-6): detection for every
// agent, and custom CLI agents from JSON configs.

import { useState } from "react";
import type { AgentInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import {
  AgentTile,
  Banner,
  Button,
  Dialog,
  Icon,
  MenuButton,
  SettingsGroup,
  StatusBadge,
  TextArea,
  confirm,
  copyText,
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

/**
 * Look for the agents again. Your shell's PATH is read first: what you just
 * installed may be in a folder that is new to it.
 */
export async function detectAgents(): Promise<void> {
  await engine.call("env.refresh", {});
  await engine.call("agent.detect", {});
  await loadAgents();
}

/** Every agent switchyard knows, and whether it can run here. */
export function DetectionList() {
  const agents = useWorkStore((s) => s.agents).filter((a) => a.id !== "fake" && a.generic !== true);
  return (
    <div className="sy-group-rows">
      {agents.map((a) => (
        <div key={a.id} className="sy-item">
          <AgentTile id={a.id} name={a.display_name} />
          <div className="sy-item-main">
            <strong>{a.display_name}</strong>{" "}
            {a.detection?.version && <span className="sy-faint sy-tabular">{a.detection.version}</span>}
            {a.detection?.path && <div className="sy-faint sy-small sy-wrap sy-selectable">{a.detection.path}</div>}
            {a.detection?.hint && <div className="sy-muted sy-small sy-selectable">{a.detection.hint}</div>}
          </div>
          <DetectionBadge agent={a} />
        </div>
      ))}
    </div>
  );
}

export function CheckAgain() {
  const [busy, setBusy] = useState(false);
  return (
    <Button
      icon={<Icon.Restart />}
      disabled={busy}
      title={t.checkAgainHint}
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
      await copyText(JSON.stringify(r.config, null, 2));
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
    <SettingsGroup id="agents-generic" title={g.title} intro={g.intro}>
      {agents.length === 0 && <p className="sy-faint">{g.none}</p>}
      {agents.map((a) => (
        <div key={a.id} className="sy-item">
          <AgentTile id={a.id} name={a.display_name} />
          <div className="sy-item-main">
            <strong>{a.display_name}</strong>
            {a.detection?.hint && <div className="sy-muted sy-small sy-selectable">{a.detection.hint}</div>}
          </div>
          <DetectionBadge agent={a} />
          <MenuButton
            size="sm"
            label={g.menu(a.display_name)}
            items={[
              { id: "edit", label: g.editConfig, icon: <Icon.Editor />, onSelect: () => void open(a.id) },
              { id: "copy", label: g.copyConfig, icon: <Icon.Copy />, onSelect: () => void copy(a) },
              {
                id: "remove",
                label: `${strings.ui.common.remove}…`,
                icon: <Icon.Trash />,
                danger: true,
                apart: true,
                onSelect: () => void remove(a),
              },
            ]}
          />
        </div>
      ))}
      <div>
        <Button
          size="sm"
          icon={<Icon.Plus size={14} />}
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
    </SettingsGroup>
  );
}

export function AgentsScreen() {
  useCommands([{ id: "agents.detect", title: t.checkAgain, group: "view", run: () => void detectAgents() }]);
  return (
    <div className="sy-screen">
      <Toolbar title={t.title}>
        <CheckAgain />
      </Toolbar>
      <div className="sy-screen-body">
        <div className="sy-page">
          <section className="sy-group" aria-label={t.title}>
            <p className="sy-muted">{t.intro}</p>
            <DetectionList />
          </section>
          <GenericAgents />
        </div>
      </div>
    </div>
  );
}
