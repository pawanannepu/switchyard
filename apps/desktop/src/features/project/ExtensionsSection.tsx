// A project's MCP servers and plugins (spec 0027, AC-5).

import { useCallback, useEffect, useState } from "react";
import type { ExtensionInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import {
  Banner,
  Button,
  Icon,
  IconButton,
  Switch,
  TextArea,
  TextField,
  confirm,
  toast,
  toastError,
} from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";

const t = strings.work.extensions;
type Kind = keyof typeof t.kinds;

const TEMPLATES: Record<Kind, string> = {
  mcp_server: `{
  "type": "stdio",
  "command": "npx",
  "args": ["-y", "@modelcontextprotocol/server-github"],
  "env": { "GITHUB_TOKEN": { "secret": "GITHUB_TOKEN" } }
}`,
  plugin: `{ "plugin": "name@marketplace" }`,
};

interface Draft {
  id: string | null;
  kind: Kind;
  name: string;
  config: string;
  enabled: boolean;
}

export function ExtensionsSection({ projectId }: { projectId: string }) {
  const [list, setList] = useState<ExtensionInfo[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    engine
      .call("extension.list", { project_id: projectId })
      .then((r) => {
        setList(r.extensions);
      })
      .catch(() => {});
  }, [projectId]);
  useEffect(load, [load]);

  const save = async (d: Draft) => {
    let config: unknown;
    try {
      config = JSON.parse(d.config);
    } catch (e) {
      setError(t.invalidJson(errorText(e)));
      return;
    }
    try {
      await engine.call("extension.save", {
        project_id: projectId,
        kind: d.kind,
        name: d.name.trim(),
        config: config as never,
        enabled: d.enabled,
        ...(d.id ? { extension_id: d.id } : {}),
      });
      toast(t.saved, "success");
      setDraft(null);
      setError(null);
      load();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const toggle = (e: ExtensionInfo, enabled: boolean) => {
    engine
      .call("extension.save", {
        project_id: projectId,
        extension_id: e.id,
        kind: e.kind,
        name: e.name,
        config: e.config,
        enabled,
      })
      .then(load)
      .catch((err: unknown) => {
        toastError(t.enabled(e.name), err);
      });
  };

  const remove = async (e: ExtensionInfo) => {
    const ok = await confirm({
      title: t.removeTitle(e.name),
      body: "",
      confirmLabel: strings.ui.common.delete,
      danger: true,
    });
    if (!ok) return;
    try {
      await engine.call("extension.delete", { extension_id: e.id });
      toast(t.removed);
      load();
    } catch (err) {
      toastError(t.remove(e.name), err);
    }
  };

  return (
    <section className="sy-stack" aria-labelledby="ps-ext">
      <h2 id="ps-ext">{t.title}</h2>
      <p className="sy-muted">{t.intro}</p>
      {list.length === 0 && !draft && <p className="sy-faint">{t.none}</p>}
      {list.map((e) => (
        <div key={e.id} className="sy-row sy-card" style={{ padding: "var(--sy-space-2) var(--sy-space-3)" }}>
          <Icon.Plug />
          <div style={{ flex: 1 }}>
            <strong>{e.name}</strong> <span className="sy-faint">· {t.kinds[e.kind as Kind]}</span>
            <div className="sy-field-hint">{t.supported[e.kind as Kind]}</div>
          </div>
          <Switch
            label={t.enabled(e.name)}
            showLabel={false}
            checked={e.enabled}
            onChange={(v) => {
              toggle(e, v);
            }}
          />
          <IconButton
            label={t.edit(e.name)}
            icon={<Icon.Editor />}
            onClick={() => {
              setDraft({
                id: e.id,
                kind: e.kind as Kind,
                name: e.name,
                config: JSON.stringify(e.config, null, 2),
                enabled: e.enabled,
              });
            }}
          />
          <IconButton label={t.remove(e.name)} icon={<Icon.Trash />} onClick={() => void remove(e)} />
        </div>
      ))}
      {draft ? (
        <div className="sy-card sy-stack" style={{ padding: "var(--sy-space-4)" }}>
          <TextField
            label={t.name}
            value={draft.name}
            spellCheck={false}
            onChange={(e) => {
              setDraft({ ...draft, name: e.target.value });
            }}
          />
          <TextArea
            label={t.config}
            rows={9}
            className="sy-mono"
            spellCheck={false}
            value={draft.config}
            onChange={(e) => {
              setDraft({ ...draft, config: e.target.value });
            }}
          />
          {error && <Banner tone="danger">{error}</Banner>}
          <div className="sy-row">
            <span className="sy-faint sy-spacer">{t.supported[draft.kind]}</span>
            <Button
              onClick={() => {
                setDraft(null);
                setError(null);
              }}
            >
              {strings.ui.common.cancel}
            </Button>
            <Button variant="primary" disabled={!draft.name.trim()} onClick={() => void save(draft)}>
              {t.save}
            </Button>
          </div>
        </div>
      ) : (
        <div className="sy-row">
          <Button
            icon={<Icon.Plus />}
            onClick={() => {
              setDraft({ id: null, kind: "mcp_server", name: "", config: TEMPLATES.mcp_server, enabled: true });
            }}
          >
            {t.addServer}
          </Button>
          <Button
            icon={<Icon.Plus />}
            onClick={() => {
              setDraft({ id: null, kind: "plugin", name: "", config: TEMPLATES.plugin, enabled: true });
            }}
          >
            {t.addPlugin}
          </Button>
        </div>
      )}
    </section>
  );
}
