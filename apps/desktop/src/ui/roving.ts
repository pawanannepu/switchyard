// Roving focus for lists, menus and toolbars (spec 0006, AC-5).

import { useCallback, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";

/**
 * Arrow keys move the active index through `count` items; Home and End jump;
 * typing a letter jumps to the next item whose label starts with it.
 */
export function useRoving(
  count: number,
  options: {
    orientation?: "vertical" | "horizontal";
    labels?: (index: number) => string;
    wrap?: boolean;
    initial?: number;
  } = {},
) {
  const { orientation = "vertical", labels, wrap = true, initial = 0 } = options;
  const [active, setActive] = useState(initial);
  const typeahead = useRef({ text: "", at: 0 });
  const clamped = count === 0 ? 0 : Math.min(active, count - 1);

  const onKeyDown = useCallback(
    (event: ReactKeyboardEvent): boolean => {
      if (count === 0) return false;
      const next = orientation === "vertical" ? "ArrowDown" : "ArrowRight";
      const prev = orientation === "vertical" ? "ArrowUp" : "ArrowLeft";
      let target: number | null = null;
      if (event.key === next) target = clamped + 1 >= count ? (wrap ? 0 : count - 1) : clamped + 1;
      else if (event.key === prev) target = clamped - 1 < 0 ? (wrap ? count - 1 : 0) : clamped - 1;
      else if (event.key === "Home") target = 0;
      else if (event.key === "End") target = count - 1;
      else if (labels && event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey) {
        const now = Date.now();
        const t = typeahead.current;
        t.text = now - t.at < 600 ? t.text + event.key.toLowerCase() : event.key.toLowerCase();
        t.at = now;
        for (let step = 1; step <= count; step += 1) {
          const i = (clamped + (t.text.length > 1 ? 0 : step)) % count;
          if (labels(i).toLowerCase().startsWith(t.text)) {
            target = i;
            break;
          }
        }
      }
      if (target === null) return false;
      event.preventDefault();
      setActive(target);
      return true;
    },
    [clamped, count, labels, orientation, wrap],
  );

  return { active: clamped, setActive, onKeyDown };
}
