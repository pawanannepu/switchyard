// The global concurrency limit (spec 0022, AC-4).

import { isNumber } from "../../engine/guards.ts";
import { saveSetting, useSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { TextField, toast, toastError, useDraft } from "../../ui/index.ts";

const t = strings.work.limits;

/** A positive integer field saved on blur; empty clears it. */
export function LimitField({
  label,
  hint,
  value,
  onSave,
}: {
  label: string;
  hint: string;
  value: number | null | undefined;
  onSave: (v: number | null) => Promise<void>;
}) {
  const [draft, setDraft] = useDraft(value, (v) => (v ? String(v) : ""));
  return (
    <div style={{ maxWidth: 220 }}>
      <TextField
        label={label}
        hint={hint}
        inputMode="numeric"
        value={draft}
        onChange={(e) => {
          setDraft(e.target.value.replace(/[^0-9]/g, ""));
        }}
        onBlur={() => {
          const n = draft ? Number.parseInt(draft, 10) : null;
          if ((n ?? null) === (value ?? null)) return;
          onSave(n && n > 0 ? n : null)
            .then(() => {
              toast(t.saved);
            })
            .catch((e: unknown) => {
              toastError(label, e);
            });
        }}
      />
    </div>
  );
}

export function LimitSettings() {
  const value = useSetting("limits.global_running", isNumber);
  return (
    <section className="sy-stack" aria-labelledby="settings-limits">
      <h2 id="settings-limits">{t.heading}</h2>
      <LimitField
        label={t.global}
        hint={t.globalHint}
        value={value}
        onSave={(v) => saveSetting("limits.global_running", v)}
      />
    </section>
  );
}
