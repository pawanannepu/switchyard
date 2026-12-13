// Usage, cost and time (spec 0023): totals per project, task, agent or
// workspace. Unknown stays unknown.

import { useEffect, useState, type ReactNode } from "react";
import type { UsageGroupBy, UsageParams, UsageRowInfo } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { formatDuration, formatMoney, formatNumber, formatPercent } from "../../i18n/format.ts";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import { EmptyState, Icon, Segmented, SelectControl, Spinner, toastError } from "../../ui/index.ts";
import { agentName, useWorkStore } from "../work/store.ts";
import { allInput, isOutdated, isPartial, total } from "./totals.ts";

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

/** How often the figures are read again while they show. */
const REFRESH_MS = 5000;

/** The usage `params` ask for, kept up to date. `null` until it is read. */
function useUsage(params: UsageParams, spanMs: number | null): UsageRowInfo[] | null {
  const query = JSON.stringify([params, spanMs]);
  const [loaded, setLoaded] = useState<{ query: string; rows: UsageRowInfo[] } | null>(null);
  useEffect(() => {
    let alive = true;
    let failed = false;
    const [asked, span] = JSON.parse(query) as [UsageParams, number | null];
    const load = () => {
      engine
        .call("usage.summary", { ...asked, ...(span === null ? {} : { since: Date.now() - span }) })
        .then((r) => {
          if (alive) setLoaded({ query, rows: r.rows });
          failed = false;
        })
        .catch((e: unknown) => {
          // Said once, not every time.
          if (alive && !failed) toastError(t.title, e);
          failed = true;
        });
    };
    load();
    const timer = setInterval(load, REFRESH_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, [query]);
  // Rows of an earlier group or period never show under the new one.
  return loaded?.query === query ? loaded.rows : null;
}

type Figures = Omit<UsageRowInfo, "key" | "label">;

/** The cells of one row, the totals' included. */
function Cells({ row }: { row: Figures }) {
  const tokens = isPartial(row.reported_runs, row.runs);
  const input = allInput(row);
  return (
    <>
      <td className="sy-num">{formatNumber(row.runs)}</td>
      <td className="sy-num">
        {formatDuration(row.working_ms)}
        <div className="sy-field-hint">{t.openFor(formatDuration(row.duration_ms))}</div>
      </td>
      <td className="sy-num">
        {cell(input, formatNumber, tokens)}
        {input !== null && (row.cache_read_tokens ?? 0) > 0 && (
          <div className="sy-field-hint">{t.cached(formatPercent((row.cache_read_tokens ?? 0) / input))}</div>
        )}
      </td>
      <td className="sy-num">{cell(row.output_tokens, formatNumber, tokens)}</td>
      <td className="sy-num">
        {cell(row.cost_micros, (n) => formatMoney(n, row.currency ?? "USD"), isPartial(row.cost_runs, row.runs))}
      </td>
    </>
  );
}

/** What is missing from a row's sums. */
function missing(row: Figures): string[] {
  return [
    ...(isPartial(row.reported_runs, row.runs) ? [t.partly(row.reported_runs, row.runs)] : []),
    ...(isPartial(row.cost_runs, row.runs) && row.cost_runs !== row.reported_runs
      ? [t.costPartly(row.cost_runs, row.runs)]
      : []),
  ];
}

export function UsageTable({ rows, group }: { rows: UsageRowInfo[]; group: UsageGroupBy }) {
  const agents = useWorkStore((s) => s.agents);
  if (rows.length === 0) return <EmptyState icon={<Icon.Chart size={28} />} title={t.none} />;
  return (
    <table className="sy-table">
      <thead>
        <tr>
          <th scope="col">{t.name}</th>
          {[t.runs, t.time, t.input, t.output, t.cost].map((name) => (
            <th key={name} scope="col" className="sy-num">
              {name}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.key}>
            <td>
              {group === "agent" ? agentName(agents, r.label) : r.label}
              {missing(r).map((text) => (
                <div key={text} className="sy-field-hint">
                  {text}
                </div>
              ))}
            </td>
            <Cells row={r} />
          </tr>
        ))}
      </tbody>
      {rows.length > 1 && (
        <tfoot>
          <tr>
            <th scope="row">{t.total}</th>
            <Cells row={total(rows)} />
          </tr>
        </tfoot>
      )}
    </table>
  );
}

function Outdated() {
  return <EmptyState icon={<Icon.Chart size={28} />} title={t.outdated} body={t.outdatedBody} />;
}

export function UsageScreen() {
  const [group, setGroup] = useState<UsageGroupBy>("project");
  const [range, setRange] = useState<Range>("month");
  const rows = useUsage({ group_by: group }, RANGE_MS[range]);
  const outdated = rows !== null && isOutdated(rows);
  const sum = rows && !outdated ? total(rows) : null;
  return (
    <div className="sy-screen">
      <Toolbar
        title={t.title}
        detail={sum && sum.runs > 0 ? t.summary(sum.runs, formatDuration(sum.working_ms)) : undefined}
      >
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
        ) : outdated ? (
          <Outdated />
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
  const rows = useUsage({ group_by: "workspace", workspace_id: workspaceId }, null);
  if (rows === null) return <EmptyState icon={<Spinner />} title={strings.ui.common.loading} />;
  if (rows.length === 0) return <EmptyState icon={<Icon.Chart size={28} />} title={t.noneHere} body={t.intro} />;
  if (isOutdated(rows)) return <Outdated />;
  const sum = total(rows);
  const tokens = isPartial(sum.reported_runs, sum.runs);
  const money = (n: number) => formatMoney(n, sum.currency ?? "USD");
  const figures: [string, ReactNode][] = [
    [t.time, formatDuration(sum.working_ms)],
    [t.open, formatDuration(sum.duration_ms)],
    [t.runs, formatNumber(sum.runs)],
    [t.cost, cell(sum.cost_micros, money, isPartial(sum.cost_runs, sum.runs))],
    [t.input, cell(allInput(sum), formatNumber, tokens)],
    [t.output, cell(sum.output_tokens, formatNumber, tokens)],
  ];
  // What the input is made of, for an agent that has a cache.
  if ((sum.cache_read_tokens ?? 0) + (sum.cache_write_tokens ?? 0) > 0) {
    figures.push(
      [t.newInput, cell(sum.input_tokens, formatNumber, tokens)],
      [t.cacheRead, cell(sum.cache_read_tokens, formatNumber, tokens)],
      [t.cacheWrite, cell(sum.cache_write_tokens, formatNumber, tokens)],
    );
  }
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
        <p className="sy-faint sy-small">{[...missing(sum).map((m) => `${m}.`), t.intro].join(" ")}</p>
      </div>
    </div>
  );
}
