// Usage, cost and time (spec 0023): totals per project, task, agent or
// workspace. Unknown stays unknown.

import { useEffect, useState } from "react";
import type { UsageGroupBy, UsageRowInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatDuration, formatMoney, formatNumber } from "../../i18n/format.ts";
import { strings } from "../../strings.ts";
import { EmptyState, Icon, Select, Spinner, Tabs, toastError } from "../../ui/index.ts";
import { agentName, useWorkStore } from "../work/store.ts";

const t = strings.work.usage;
type Range = keyof typeof t.ranges;
const RANGE_MS: Record<Range, number | null> = {
  day: 86_400_000,
  week: 7 * 86_400_000,
  month: 30 * 86_400_000,
  all: null,
};

function cell(value: number | null | undefined, format: (n: number) => string, partly: boolean) {
  if (value === null || value === undefined) return <span className="sy-faint">{t.unknown}</span>;
  return (
    <span title={partly ? undefined : undefined}>
      {partly ? "≥ " : ""}
      {format(value)}
    </span>
  );
}

export function UsageTable({ rows, group }: { rows: UsageRowInfo[]; group: UsageGroupBy }) {
  const agents = useWorkStore((s) => s.agents);
  if (rows.length === 0) return <p className="sy-faint">{t.none}</p>;
  return (
    <table className="sy-table">
      <thead>
        <tr>
          <th scope="col">{t.name}</th>
          <th scope="col" className="sy-num">
            {t.runs}
          </th>
          <th scope="col" className="sy-num">
            {t.time}
          </th>
          <th scope="col" className="sy-num">
            {t.input}
          </th>
          <th scope="col" className="sy-num">
            {t.output}
          </th>
          <th scope="col" className="sy-num">
            {t.cost}
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => {
          const partly = r.reported_runs > 0 && r.reported_runs < r.runs;
          return (
            <tr key={r.key}>
              <td>
                {group === "agent" ? agentName(agents, r.label) : r.label}
                {r.reported_runs < r.runs && <div className="sy-field-hint">{t.partly(r.reported_runs, r.runs)}</div>}
              </td>
              <td className="sy-num">{formatNumber(r.runs)}</td>
              <td className="sy-num">{formatDuration(r.duration_ms)}</td>
              <td className="sy-num">{cell(r.input_tokens, formatNumber, partly)}</td>
              <td className="sy-num">{cell(r.output_tokens, formatNumber, partly)}</td>
              <td className="sy-num">{cell(r.cost_micros, (n) => formatMoney(n, r.currency ?? "USD"), partly)}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function UsageScreen() {
  const [group, setGroup] = useState<UsageGroupBy>("project");
  const [range, setRange] = useState<Range>("month");
  const [loaded, setLoaded] = useState<{ query: string; rows: UsageRowInfo[] } | null>(null);
  // Rows of an earlier group or range never show under the new one.
  const query = `${group}|${range}`;
  const rows = loaded?.query === query ? loaded.rows : null;
  useEffect(() => {
    const span = RANGE_MS[range];
    let alive = true;
    engine
      .call("usage.summary", { group_by: group, ...(span ? { since: Date.now() - span } : {}) })
      .then((r) => {
        if (alive) setLoaded({ query, rows: r.rows });
      })
      .catch((e: unknown) => {
        toastError(t.title, e);
      });
    return () => {
      alive = false;
    };
  }, [group, range, query]);
  const groups = (["project", "task", "agent"] as const).map((g) => ({ id: g, label: t.groups[g] }));
  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{t.title}</h1>
        <span className="sy-spacer" />
        <div style={{ width: 180 }}>
          <Select
            label={t.range}
            hideLabel
            value={range}
            options={(Object.keys(t.ranges) as Range[]).map((r) => ({ value: r, label: t.ranges[r] }))}
            onChange={(e) => {
              setRange(e.target.value as Range);
            }}
          />
        </div>
      </header>
      <Tabs
        label={t.groupBy}
        tabs={groups}
        selected={group}
        onSelect={(id) => {
          setGroup(id as UsageGroupBy);
        }}
      />
      <div className="sy-screen-body">
        <div className="sy-content sy-stack">
          <p className="sy-muted">{t.intro}</p>
          {rows === null ? (
            <Spinner />
          ) : rows.length === 0 ? (
            <EmptyState icon={<Icon.History size={28} />} title={t.none} />
          ) : (
            <UsageTable rows={rows} group={group} />
          )}
        </div>
      </div>
    </div>
  );
}

/** One workspace's usage (its tab). */
export function WorkspaceUsage({ workspaceId }: { workspaceId: string }) {
  const stamp = useWorkStore((s) => s.workspaces[workspaceId]?.status);
  const [rows, setRows] = useState<UsageRowInfo[] | null>(null);
  useEffect(() => {
    engine
      .call("usage.summary", { group_by: "workspace", workspace_id: workspaceId })
      .then((r) => {
        setRows(r.rows);
      })
      .catch(() => {});
  }, [workspaceId, stamp]);
  return (
    <div style={{ padding: "var(--sy-space-4)" }}>
      {rows === null ? <Spinner /> : <UsageTable rows={rows} group="workspace" />}
    </div>
  );
}
