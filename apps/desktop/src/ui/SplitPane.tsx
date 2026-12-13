// Two panes side by side with a divider you can drag, or move with the arrow
// keys (spec 0006, AC-5). It remembers its width.

import { useRef, useState, type PointerEvent, type ReactNode } from "react";

const STEP = 24;

function remembered(name: string, initial: number): number {
  try {
    const width = Number(localStorage.getItem(`sy.split.${name}`));
    return Number.isFinite(width) && width > 0 ? width : initial;
  } catch {
    return initial;
  }
}

function remember(name: string, width: number): void {
  try {
    localStorage.setItem(`sy.split.${name}`, String(width));
  } catch {
    // Private mode or a full store: it starts at its usual width next time.
  }
}

export function SplitPane({
  name,
  start,
  end,
  initial = 360,
  min = 240,
  max = 720,
  label,
  collapsed = false,
  stacks = false,
}: {
  /** What its width is remembered under. */
  name: string;
  start: ReactNode;
  end: ReactNode;
  initial?: number;
  min?: number;
  max?: number;
  label: string;
  /** Show the second pane alone. */
  collapsed?: boolean;
  /** Put the first pane above the second where both don't fit side by side. */
  stacks?: boolean;
}) {
  const clamp = (w: number) => Math.round(Math.min(max, Math.max(min, w)));
  const [width, setWidth] = useState(() => clamp(remembered(name, initial)));
  const [dragging, setDragging] = useState(false);
  /** From the divider to where it was grabbed. */
  const grip = useRef(0);

  const move = (next: number) => {
    setWidth(clamp(next));
    remember(name, clamp(next));
  };
  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    grip.current = e.clientX - width;
    setDragging(true);
    // Dragging must not select what it passes over.
    e.preventDefault();
  };

  const panes = (
    <div className="sy-split">
      {!collapsed && (
        <div className="sy-split-side" style={{ width }}>
          {start}
        </div>
      )}
      {/* A focusable separator is an interactive widget in ARIA; the rules only know the static kind. */}
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions */}
      <div
        className="sy-split-handle"
        hidden={collapsed}
        data-dragging={dragging}
        role="separator"
        aria-orientation="vertical"
        aria-label={label}
        aria-valuenow={width}
        aria-valuemin={min}
        aria-valuemax={max}
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        onPointerDown={onPointerDown}
        onPointerMove={(e) => {
          if (dragging) move(e.clientX - grip.current);
        }}
        onLostPointerCapture={() => {
          setDragging(false);
        }}
        onDoubleClick={() => {
          move(initial);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") move(width - STEP);
          else if (e.key === "ArrowRight") move(width + STEP);
          else if (e.key === "Home") move(min);
          else if (e.key === "End") move(max);
          else return;
          e.preventDefault();
        }}
      />
      <div className="sy-split-main">{end}</div>
    </div>
  );
  return stacks ? <div className="sy-split-room">{panes}</div> : panes;
}
