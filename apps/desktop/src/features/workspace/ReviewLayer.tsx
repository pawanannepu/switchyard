// The review layer on the diff (spec 0017): accept and reject hunks or
// lines, edit in place, comment and send comments to the agent.

import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import type { DiffFile, DiffHunk, ReviewComment } from "@switchyard/protocol";
import { engine } from "../../engine/client.ts";
import { strings } from "../../strings.ts";
import { Button, Dialog, Icon, IconButton, TextArea, confirm, toast, toastError } from "../../ui/index.ts";
import { errorText } from "../work/errors.ts";
import type { DiffReview } from "./DiffView.tsx";

const t = strings.work.review;

/** A stable key for a hunk's content. */
export function hunkKey(file: DiffFile, hunk: DiffHunk): string {
  let h = 2166136261;
  const text = `${file.path}\n${hunk.header}\n${hunk.lines.map((l) => l.kind + l.text).join("\n")}`;
  for (let i = 0; i < text.length; i += 1) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return `${file.path}:${(h >>> 0).toString(16)}`;
}

function loadReviewed(workspaceId: string): Set<string> {
  try {
    const raw = localStorage.getItem(`sy.reviewed.${workspaceId}`);
    return new Set(raw ? (JSON.parse(raw) as string[]) : []);
  } catch {
    return new Set();
  }
}

function saveReviewed(workspaceId: string, keys: Set<string>): void {
  try {
    localStorage.setItem(`sy.reviewed.${workspaceId}`, JSON.stringify([...keys].slice(-2000)));
  } catch {
    // A full store only loses review marks.
  }
}

function EditDialog({
  workspaceId,
  file,
  hunk,
  onClose,
  onSaved,
}: {
  workspaceId: string;
  file: DiffFile;
  hunk: DiffHunk;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [loaded, setLoaded] = useState<{ content: string; hash: string } | null>(null);
  const [draft, setDraft] = useState("");
  const start = hunk.new_start;
  const count = hunk.new_lines;
  useEffect(() => {
    engine
      .call("workspace.file_read", { workspace_id: workspaceId, path: file.path })
      .then((f) => {
        setLoaded({ content: f.content, hash: f.hash });
        const lines = f.content.split("\n");
        setDraft(lines.slice(Math.max(0, start - 1), Math.max(0, start - 1) + count).join("\n"));
      })
      .catch((e: unknown) => {
        toastError(t.edit, e);
        onClose();
      });
  }, [workspaceId, file.path, start, count, onClose]);
  const save = async () => {
    if (!loaded) return;
    const lines = loaded.content.split("\n");
    const from = Math.max(0, start - 1);
    const next = [...lines.slice(0, from), ...draft.split("\n"), ...lines.slice(from + count)].join("\n");
    try {
      await engine.call("workspace.file_write", {
        workspace_id: workspaceId,
        path: file.path,
        content: next,
        expected_hash: loaded.hash,
      });
      toast(t.saved, "success");
      onSaved();
      onClose();
    } catch (e) {
      toast(errorText(e), "danger");
    }
  };
  return (
    <Dialog
      title={t.editTitle(file.path)}
      description={t.editHint}
      size="lg"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{strings.ui.common.cancel}</Button>
          <Button variant="primary" disabled={!loaded} onClick={() => void save()}>
            {strings.ui.common.save}
          </Button>
        </>
      }
    >
      <TextArea
        label={file.path}
        hideLabel
        rows={Math.min(30, Math.max(6, count + 2))}
        className="sy-mono"
        spellCheck={false}
        value={draft}
        onChange={(e) => {
          setDraft(e.target.value);
        }}
      />
    </Dialog>
  );
}

function CommentThread({ comments, onChanged }: { comments: ReviewComment[]; onChanged: () => void }) {
  return (
    <div className="sy-stack" style={{ gap: "var(--sy-space-2)" }}>
      {comments.map((c) => (
        <div key={c.id} className="sy-row" style={{ alignItems: "flex-start" }}>
          <Icon.Comment />
          <div style={{ flex: 1, whiteSpace: "pre-wrap" }}>{c.body}</div>
          <span
            className="sy-status"
            data-tone={c.state === "draft" ? "waiting" : c.state === "sent" ? "running" : "finished"}
          >
            {t.states[c.state]}
          </span>
          {c.state !== "resolved" && (
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                engine
                  .call("review.comment_update", { comment_id: c.id, state: "resolved" })
                  .then(onChanged)
                  .catch((e: unknown) => {
                    toastError(t.resolve, e);
                  });
              }}
            >
              {t.resolve}
            </Button>
          )}
          <IconButton
            size="sm"
            label={t.deleteComment}
            icon={<Icon.Trash />}
            onClick={() => {
              engine
                .call("review.comment_delete", { comment_id: c.id })
                .then(onChanged)
                .catch((e: unknown) => {
                  toastError(t.deleteComment, e);
                });
            }}
          />
        </div>
      ))}
    </div>
  );
}

function Composer({ onSubmit, onCancel }: { onSubmit: (body: string) => void; onCancel: () => void }) {
  const [body, setBody] = useState("");
  return (
    <form
      className="sy-stack"
      style={{ gap: "var(--sy-space-2)" }}
      onSubmit={(e) => {
        e.preventDefault();
        if (body.trim()) onSubmit(body);
      }}
    >
      <TextArea
        label={t.comment}
        hideLabel
        rows={2}
        placeholder={t.commentPlaceholder}
        value={body}
        // eslint-disable-next-line jsx-a11y/no-autofocus
        autoFocus
        onChange={(e) => {
          setBody(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            if (body.trim()) onSubmit(body);
          } else if (e.key === "Escape") {
            e.preventDefault();
            onCancel();
          }
        }}
      />
      <div className="sy-row">
        <Button type="submit" size="sm" variant="primary" disabled={!body.trim()}>
          {t.addComment}
        </Button>
        <Button size="sm" onClick={onCancel}>
          {strings.ui.common.cancel}
        </Button>
      </div>
    </form>
  );
}

/** The review layer for one workspace's diff, plus its toolbar. */
export function useReview(
  workspaceId: string,
  reload: () => void,
): { review: DiffReview; toolbar: ReactNode; editor: ReactNode } {
  const [reviewed, setReviewed] = useState<Set<string>>(() => loadReviewed(workspaceId));
  const [selected, setSelected] = useState<Map<string, Set<number>>>(new Map());
  const [comments, setComments] = useState<ReviewComment[]>([]);
  const [composing, setComposing] = useState<{ path: string; line: number; quoted: string[] } | null>(null);
  const [editing, setEditing] = useState<{ file: DiffFile; hunk: DiffHunk } | null>(null);

  const loadComments = useCallback(() => {
    engine
      .call("review.comments", { workspace_id: workspaceId })
      .then((r) => {
        setComments(r.comments);
      })
      .catch(() => {});
  }, [workspaceId]);
  useEffect(loadComments, [loadComments]);

  const toggleReviewed = useCallback(
    (key: string) => {
      setReviewed((prev) => {
        const next = new Set(prev);
        if (next.has(key)) next.delete(key);
        else next.add(key);
        saveReviewed(workspaceId, next);
        return next;
      });
    },
    [workspaceId],
  );

  const reject = useCallback(
    async (file: DiffFile, hunk: DiffHunk) => {
      const key = hunkKey(file, hunk);
      const lines = selected.get(key);
      const ok = await confirm({ title: t.rejectTitle, body: t.rejectBody, confirmLabel: t.reject, danger: true });
      if (!ok) return;
      try {
        await engine.call("workspace.hunk", {
          workspace_id: workspaceId,
          path: file.path,
          ...(file.old_path ? { old_path: file.old_path } : {}),
          change: file.change,
          hunk,
          ...(lines && lines.size > 0 ? { lines: [...lines] } : {}),
          confirm: true,
        });
        toast(t.rejected, "success");
        setSelected((prev) => {
          const next = new Map(prev);
          next.delete(key);
          return next;
        });
        reload();
      } catch (e) {
        toast(errorText(e), "danger");
        reload();
      }
    },
    [selected, workspaceId, reload],
  );

  const addComment = useCallback(
    async (body: string) => {
      if (!composing) return;
      try {
        await engine.call("review.comment_add", {
          workspace_id: workspaceId,
          path: composing.path,
          line_start: composing.line,
          line_end: composing.line,
          side: "new",
          body,
          quoted: composing.quoted,
        });
        setComposing(null);
        loadComments();
      } catch (e) {
        toastError(t.addComment, e);
      }
    },
    [composing, workspaceId, loadComments],
  );

  const drafts = comments.filter((c) => c.state === "draft").length;

  const review = useMemo<DiffReview>(
    () => ({
      hunkActions: (file, hunk) => {
        const key = hunkKey(file, hunk);
        const isReviewed = reviewed.has(key);
        const picked = selected.get(key)?.size ?? 0;
        const lastNew = [...hunk.lines].reverse().find((l) => l.new_no != null)?.new_no ?? hunk.new_start;
        return (
          <span className="sy-row" data-hunk-key={key}>
            <Button
              size="sm"
              variant={isReviewed ? "default" : "ghost"}
              icon={<Icon.Check size={14} />}
              onClick={() => {
                toggleReviewed(key);
              }}
              aria-pressed={isReviewed}
            >
              {isReviewed ? t.accepted : t.accept}
            </Button>
            <Button
              size="sm"
              variant={picked > 0 ? "danger" : "ghost"}
              icon={<Icon.Close size={14} />}
              onClick={() => void reject(file, hunk)}
            >
              {picked > 0 ? t.rejectLines(picked) : t.reject}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<Icon.Comment size={14} />}
              onClick={() => {
                setComposing({
                  path: file.path,
                  line: lastNew,
                  quoted: hunk.lines
                    .filter((l) => l.kind !== "del")
                    .slice(-3)
                    .map((l) => l.text),
                });
              }}
            >
              {t.comment}
            </Button>
            {file.change !== "deleted" && !file.binary && (
              <Button
                size="sm"
                variant="ghost"
                icon={<Icon.Editor size={14} />}
                onClick={() => {
                  setEditing({ file, hunk });
                }}
              >
                {t.edit}
              </Button>
            )}
          </span>
        );
      },
      lineGutter: (file, hunk, index) => {
        const line = hunk.lines[index];
        if (!line || line.kind === "context") return null;
        const key = hunkKey(file, hunk);
        const set = selected.get(key);
        const checked = set?.has(index) ?? false;
        return (
          <input
            type="checkbox"
            aria-label={t.selectLine(String(line.new_no ?? line.old_no ?? index))}
            checked={checked}
            onChange={() => {
              setSelected((prev) => {
                const next = new Map(prev);
                const s = new Set(next.get(key) ?? []);
                if (s.has(index)) s.delete(index);
                else s.add(index);
                next.set(key, s);
                return next;
              });
            }}
          />
        );
      },
      lineAfter: (file, line) => {
        const here = comments.filter(
          (c) => c.path === file.path && c.side === "new" && line.new_no != null && c.line_end === line.new_no,
        );
        const composeHere = composing && composing.path === file.path && line.new_no === composing.line;
        if (here.length === 0 && !composeHere) return null;
        return (
          <div className="sy-stack" style={{ gap: "var(--sy-space-2)" }}>
            {here.length > 0 && <CommentThread comments={here} onChanged={loadComments} />}
            {composeHere && (
              <Composer
                onSubmit={(body) => void addComment(body)}
                onCancel={() => {
                  setComposing(null);
                }}
              />
            )}
          </div>
        );
      },
    }),
    [reviewed, selected, comments, composing, toggleReviewed, reject, addComment, loadComments],
  );

  const toolbar = drafts > 0 && (
    <Button
      size="sm"
      variant="primary"
      icon={<Icon.Comment />}
      onClick={() => {
        engine
          .call("review.send", { workspace_id: workspaceId })
          .then(() => {
            toast(t.sent, "success");
            loadComments();
          })
          .catch((e: unknown) => {
            toastError(t.send(drafts), e);
          });
      }}
    >
      {t.send(drafts)}
    </Button>
  );

  const editor = editing && (
    <EditDialog
      workspaceId={workspaceId}
      file={editing.file}
      hunk={editing.hunk}
      onClose={() => {
        setEditing(null);
      }}
      onSaved={reload}
    />
  );

  return { review, toolbar, editor };
}
