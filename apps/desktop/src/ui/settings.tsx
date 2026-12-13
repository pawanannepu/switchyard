// Pages of settings: groups of rows, as in System Settings, with an index of
// the groups beside them (spec 0033).

import { useId, useRef, useState, type ReactNode } from "react";

/** A titled group. Its children are its rows. */
export function SettingsGroup({
  id,
  title,
  intro,
  children,
}: {
  id: string;
  title: string;
  intro?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <section className="sy-group" aria-labelledby={id}>
      <h2 id={id} tabIndex={-1}>
        {title}
      </h2>
      {intro && <p className="sy-muted">{intro}</p>}
      {children && <div className="sy-group-rows">{children}</div>}
    </section>
  );
}

/** What a setting is on the left, the control on the right. The label belongs to the control. */
export function SettingRow({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: ReactNode;
  /** The control, given the id its label points at. */
  children: (id: string) => ReactNode;
}) {
  const id = useId();
  return (
    <div className="sy-setting">
      <div className="sy-setting-text">
        <label htmlFor={id}>{label}</label>
        {hint && <p className="sy-field-hint">{hint}</p>}
      </div>
      {children(id)}
    </div>
  );
}

/** Groups below each other, and links that take you to one. */
export function SettingsPage({
  label,
  index,
  children,
}: {
  /** Names the index for a screen reader. */
  label: string;
  /** The groups' ids and titles, in order. */
  index: readonly (readonly [id: string, title: string])[];
  children: ReactNode;
}) {
  const page = useRef<HTMLDivElement>(null);
  const [current, setCurrent] = useState(index[0]?.[0] ?? "");
  const follow = () => {
    const el = page.current;
    if (!el) return;
    const top = el.getBoundingClientRect().top + 90;
    const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 4;
    const passed = index.filter(
      ([id]) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) <= top,
    );
    const here = atEnd ? index.at(-1) : (passed.at(-1) ?? index[0]);
    if (here) setCurrent(here[0]);
  };
  return (
    <div className="sy-settings">
      <nav className="sy-settings-index" aria-label={label}>
        {index.map(([id, title]) => (
          <button
            key={id}
            type="button"
            className="sy-nav-link"
            aria-current={id === current ? "true" : undefined}
            data-status={id === current ? "active" : undefined}
            onClick={() => {
              const heading = document.getElementById(id);
              heading?.scrollIntoView({ block: "start" });
              heading?.focus({ preventScroll: true });
              setCurrent(id);
            }}
          >
            <span className="sy-truncate">{title}</span>
          </button>
        ))}
      </nav>
      <div ref={page} className="sy-settings-page" onScroll={follow}>
        <div className="sy-settings-groups">{children}</div>
      </div>
    </div>
  );
}
