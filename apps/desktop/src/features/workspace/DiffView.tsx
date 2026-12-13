// The workspace's changes against its base (spec 0007, AC-8; spec 0014 adds
// line review: hunk accept and reject, edits and comments).

import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { DiffFile, DiffHunk, WorkspaceDiff } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Banner, EmptyState, Icon, IconButton, Spinner, useRoving } from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";

const t = strings.work.diff;

/** Hooks a review layer adds to the plain diff (spec 0014). */
export interface DiffReview {
  /** Extra controls on a hunk's header. */
  hunkActions?: (file: DiffFile, hunk: DiffHunk, index: number) => ReactNode;
  /** Extra controls on a line (a comment button). */
  lineGutter?: (file: DiffFile, hunk: DiffHunk, lineIndex: number) => ReactNode;
  /** Content under a line (comment threads). */
  lineAfter?: (file: DiffFile, line: { old_no?: number | null; new_no?: number | null }) => ReactNode;
  /** Extra controls in the file header. */
  fileActions?: (file: DiffFile) => ReactNode;
}

function changeLabel(f: DiffFile): string | null {
  if (f.untracked) return t.untracked;
  switch (f.change) {
    case "added":
      return t.added;
    case "deleted":
      return t.deleted;
    case "renamed":
      return f.old_path ? t.renamed(f.old_path) : null;
    case "modified":
      return null;
  }
}

/** One letter per kind of change, as git writes them. */
const KIND: Record<DiffFile["change"], string> = { added: "A", modified: "M", deleted: "D", renamed: "R" };

/** Load a workspace's diff; reload when `version` changes. */
export function useDiff(workspaceId: string, version: string) {
  const [diff, setDiff] = useState<WorkspaceDiff | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  // Loading until the current request (not an earlier one) has settled.
  const request = `${workspaceId}|${version}|${String(tick)}`;
  const [settled, setSettled] = useState<string | null>(null);
  const loading = settled !== request;
  useEffect(() => {
    let alive = true;
    engine
      .call("workspace.diff", { workspace_id: workspaceId })
      .then((d) => {
        if (!alive) return;
        setDiff(d);
        setError(null);
      })
      .catch((e: unknown) => {
        if (alive) setError(errorText(e));
      })
      .finally(() => {
        if (alive) setSettled(request);
      });
    return () => {
      alive = false;
    };
  }, [workspaceId, request]);
  const reload = useCallback(() => {
    setTick((n) => n + 1);
  }, []);
  return { diff, error, loading, reload };
}

const HunkView = memo(function HunkView({
  file,
  hunk,
  index,
  review,
}: {
  file: DiffFile;
  hunk: DiffHunk;
  index: number;
  review?: DiffReview | undefined;
}) {
  return (
    <tbody className="sy-hunk">
      <tr className="sy-hunk-head" tabIndex={-1} data-hunk-index={index}>
        <td colSpan={3}>
          <div className="sy-row">
            <span className="sy-mono sy-faint sy-truncate">{hunk.header}</span>
            <span className="sy-spacer" />
            {review?.hunkActions?.(file, hunk, index)}
          </div>
        </td>
      </tr>
      {hunk.lines.map((_line, i) => (
        <LineRow key={i} file={file} hunk={hunk} index={i} review={review} />
      ))}
    </tbody>
  );
});

function LineRow({
  file,
  hunk,
  index,
  review,
}: {
  file: DiffFile;
  hunk: DiffHunk;
  index: number;
  review?: DiffReview | undefined;
}) {
  const line = hunk.lines[index];
  if (!line) return null;
  const marker = line.kind === "add" ? "+" : line.kind === "del" ? "−" : " ";
  const after = review?.lineAfter?.(file, line);
  return (
    <>
      <tr className="sy-line" data-kind={line.kind}>
        <td className="sy-line-no" aria-hidden="true">
          {line.old_no ?? ""}
        </td>
        <td className="sy-line-no" aria-hidden="true">
          {line.new_no ?? ""}
        </td>
        <td className="sy-line-text">
          {review?.lineGutter && <span className="sy-line-gutter">{review.lineGutter(file, hunk, index)}</span>}
          <span className="sy-visually-hidden">
            {line.kind === "add" ? t.lineAdded : line.kind === "del" ? t.lineRemoved : ""}
          </span>
          <span className="sy-line-marker" aria-hidden="true">
            {marker}
          </span>
          {line.text}
          {line.no_newline && <span className="sy-faint"> ⏎ {t.noNewline}</span>}
        </td>
      </tr>
      {after && (
        <tr className="sy-line-after">
          <td colSpan={3}>{after}</td>
        </tr>
      )}
    </>
  );
}

export function FileDiff({ file, review }: { file: DiffFile; review?: DiffReview | undefined }) {
  const label = changeLabel(file);
  return (
    <section aria-label={file.path}>
      <header className="sy-file-diff-head">
        <span className="sy-mono">{file.path}</span>
        {label && <span className="sy-faint">{label}</span>}
        <span className="sy-diff-stat sy-tabular">
          <span className="sy-add">+{file.additions}</span> <span className="sy-del">−{file.deletions}</span>
        </span>
        <span className="sy-spacer" />
        {review?.fileActions?.(file)}
      </header>
      {file.binary ? (
        <p className="sy-muted" style={{ padding: "var(--sy-space-3)" }}>
          {t.binary}
        </p>
      ) : (
        <table className="sy-diff-table">
          {file.hunks.map((h, i) => (
            <HunkView
              key={`${String(h.old_start)}-${String(h.new_start)}-${String(i)}`}
              file={file}
              hunk={h}
              index={i}
              review={review}
            />
          ))}
        </table>
      )}
    </section>
  );
}

export function DiffView({
  workspaceId,
  version,
  review,
  toolbar,
}: {
  workspaceId: string;
  version: string;
  review?: DiffReview;
  toolbar?: ReactNode;
}) {
  const { diff, error, loading, reload } = useDiff(workspaceId, version);
  const files = useMemo(() => diff?.files ?? [], [diff]);
  const listRef = useRef<HTMLDivElement>(null);
  const { active, setActive, onKeyDown } = useRoving(files.length, {
    labels: (i) => files[i]?.path.split("/").pop() ?? "",
  });
  // The agent adds and removes files while you read one: stay with it.
  const [reading, setReading] = useState<string | null>(null);
  const still = files.findIndex((f) => f.path === reading);
  if (still >= 0 && still !== active) setActive(still);
  const choose = (i: number) => {
    setReading(files[i]?.path ?? null);
    setActive(i);
  };
  const current = files[active];

  const totals = useMemo(
    () => files.reduce((acc, f) => ({ add: acc.add + f.additions, del: acc.del + f.deletions }), { add: 0, del: 0 }),
    [files],
  );

  if (!diff && loading) return <EmptyState icon={<Spinner />} title={t.loading} />;
  if (error && !diff) return <EmptyState icon={<Icon.Alert size={28} />} title={t.failed} body={error} />;
  if (!diff) return null;

  return (
    <div className="sy-diff">
      <div className="sy-diff-bar">
        <span>{t.fileCount(files.length)}</span>
        <span className="sy-diff-stat sy-tabular">
          <span className="sy-add">+{totals.add}</span> <span className="sy-del">−{totals.del}</span>
        </span>
        {diff.commits_ahead > 0 && <span className="sy-faint">{t.commits(diff.commits_ahead)}</span>}
        {loading && <Spinner />}
        <span className="sy-spacer" />
        {toolbar}
        <IconButton size="sm" label={t.refresh} icon={<Icon.Restart size={14} />} onClick={reload} />
      </div>
      {diff.truncated && <Banner tone="warning">{t.truncated}</Banner>}
      {files.length === 0 ? (
        <EmptyState icon={<Icon.Diff size={28} />} title={t.none} body={t.noneBody} />
      ) : (
        <div className="sy-diff-body">
          <div
            ref={listRef}
            className="sy-listbox sy-diff-files"
            role="listbox"
            aria-label={t.files}
            tabIndex={0}
            aria-activedescendant={current ? `diff-file-${String(files.indexOf(current))}` : undefined}
            onKeyDown={(e) => {
              setReading(null);
              onKeyDown(e);
            }}
            onBlur={() => {
              setReading(current?.path ?? null);
            }}
          >
            {files.map((f, i) => (
              // The list owns focus (aria-activedescendant); clicks still select.
              // eslint-disable-next-line jsx-a11y/click-events-have-key-events
              <div
                key={f.path}
                id={`diff-file-${String(i)}`}
                role="option"
                aria-selected={f === current}
                tabIndex={-1}
                className="sy-option"
                onClick={() => {
                  choose(i);
                  listRef.current?.focus();
                }}
              >
                <span className="sy-diff-kind" data-kind={f.change} title={changeLabel(f) ?? t.modified}>
                  {KIND[f.change]}
                </span>
                <span className="sy-truncate" title={f.path}>
                  {f.path.split("/").pop()}
                  <span className="sy-faint">
                    {" "}
                    {f.path.includes("/") ? f.path.slice(0, f.path.lastIndexOf("/")) : ""}
                  </span>
                </span>
                <span className="sy-spacer" />
                <span className="sy-diff-stat sy-tabular">
                  <span className="sy-add">+{f.additions}</span> <span className="sy-del">−{f.deletions}</span>
                </span>
              </div>
            ))}
          </div>
          {/* The review keys act on the focused hunk (spec 0017, AC-5). */}
          {/* eslint-disable-next-line jsx-a11y/no-static-element-interactions */}
          <div
            className="sy-diff-main"
            onKeyDown={(e) => {
              if (e.metaKey || e.ctrlKey || e.altKey) return;
              const target = e.target as HTMLElement;
              if (target.closest("textarea, input[type=text]")) return;
              const heads = [...e.currentTarget.querySelectorAll<HTMLElement>(".sy-hunk-head")];
              const at = heads.findIndex((h) => h.contains(target) || h === target);
              const focusHunk = (i: number) => heads[Math.max(0, Math.min(heads.length - 1, i))]?.focus();
              const press = (n: number) =>
                heads[Math.max(0, at)]?.querySelectorAll<HTMLButtonElement>("button")[n]?.click();
              const keys: Record<string, () => void> = {
                j: () => {
                  focusHunk(at + 1);
                },
                n: () => {
                  focusHunk(at + 1);
                },
                k: () => {
                  focusHunk(at - 1);
                },
                p: () => {
                  focusHunk(at - 1);
                },
                a: () => {
                  press(0);
                },
                r: () => {
                  press(1);
                },
                c: () => {
                  press(2);
                },
                e: () => {
                  press(3);
                },
                "]": () => {
                  choose(Math.min(files.length - 1, active + 1));
                },
                "[": () => {
                  choose(Math.max(0, active - 1));
                },
              };
              const run = keys[e.key];
              if (!run) return;
              e.preventDefault();
              run();
            }}
          >
            {current && <FileDiff file={current} review={review} />}
          </div>
        </div>
      )}
    </div>
  );
}
