// Usage, cost and time (spec 0023): totals per project, task, agent or
// workspace. Unknown stays unknown.

import { useEffect, useState, type ReactNode } from "react";
import type { UsageGroupBy, UsageRowInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatDuration, formatMoney, formatNumber } from "../../i18n/format.ts";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import { EmptyState, Icon, Segmented, SelectControl, Spinner, toastError } from "../../ui/index.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { isPartial, total } from "./totals.ts";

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
  // Some runs didn't report it, so this is the least it can be.
  return (
    <span>
      {partly ? "≥ " : ""}
      {format(value)}
    </span>
  );
}

export function UsageTable({ rows, group }: { rows: UsageRowInfo[]; group: UsageGroupBy }) {
  const agents = useWorkStore((s) => s.agents);
  if (rows.length === 0) return <EmptyState icon={<Icon.Chart size={28} />} title={t.none} />;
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
          const partly = isPartial(r);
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
      {rows.length > 1 && <Totals rows={rows} />}
    </table>
  );
}

function Totals({ rows }: { rows: UsageRowInfo[] }) {
  const sum = total(rows);
  const partly = isPartial(sum);
  return (
    <tfoot>
      <tr>
        <th scope="row">{t.total}</th>
        <td className="sy-num">{formatNumber(sum.runs)}</td>
        <td className="sy-num">{formatDuration(sum.duration_ms)}</td>
        <td className="sy-num">{cell(sum.input_tokens, formatNumber, partly)}</td>
        <td className="sy-num">{cell(sum.output_tokens, formatNumber, partly)}</td>
        <td className="sy-num">{cell(sum.cost_micros, (n) => formatMoney(n, sum.currency ?? "USD"), partly)}</td>
      </tr>
    </tfoot>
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
  const runs = rows?.reduce((n, r) => n + r.runs, 0) ?? 0;
  const time = rows?.reduce((n, r) => n + r.duration_ms, 0) ?? 0;
  return (
    <div className="sy-screen">
      <Toolbar title={t.title} detail={runs > 0 ? t.summary(runs, formatDuration(time)) : undefined}>
        <SelectControl
          aria-label={t.range}
          style={{ width: 150 }}
          value={range}
          options={(Object.keys(t.ranges) as Range[]).map((r) => ({ value: r, label: t.ranges[r] }))}
          onChange={(e) => {
            setRange(e.target.value as Range);
          }}
        />
        <Segmented
          label={t.groupBy}
          selected={group}
          onSelect={setGroup}
          segments={(["project", "task", "agent"] as const).map((g) => ({ id: g, label: t.groups[g] }))}
        />
      </Toolbar>
      <div className="sy-screen-body">
        {rows === null ? (
          <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />
        ) : rows.length === 0 ? (
          <EmptyState icon={<Icon.Chart size={28} />} title={t.none} body={t.intro} />
        ) : (
          <div className="sy-page">
            {/* It scrolls sideways in a narrow window, also with the arrow keys. */}
            {/* eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex */}
            <div className="sy-card" role="region" aria-label={t.title} tabIndex={0}>
              <UsageTable rows={rows} group={group} />
            </div>
            <p className="sy-faint sy-small">{t.intro}</p>
          </div>
        )}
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
  if (rows === null) return <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />;
  if (rows.length === 0) return <EmptyState icon={<Icon.Chart size={28} />} title={t.noneHere} body={t.intro} />;
  const sum = total(rows);
  const partly = isPartial(sum);
  const figures: [string, ReactNode][] = [
    [t.time, formatDuration(sum.duration_ms)],
    [t.runs, formatNumber(sum.runs)],
    [t.cost, cell(sum.cost_micros, (n) => formatMoney(n, sum.currency ?? "USD"), partly)],
    [t.input, cell(sum.input_tokens, formatNumber, partly)],
    [t.output, cell(sum.output_tokens, formatNumber, partly)],
  ];
  // Few agents have a cache to speak of.
  if (sum.cache_read_tokens != null) figures.push([t.cacheRead, cell(sum.cache_read_tokens, formatNumber, partly)]);
  if (sum.cache_write_tokens != null) figures.push([t.cacheWrite, cell(sum.cache_write_tokens, formatNumber, partly)]);
  return (
    <div className="sy-screen-body">
      <div className="sy-page">
        <dl className="sy-card sy-figures">
          {figures.map(([name, value]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
        <p className="sy-faint sy-small">
          {sum.reported_runs < sum.runs && `${t.partly(sum.reported_runs, sum.runs)}. `}
          {t.intro}
        </p>
      </div>
    </div>
  );
}
