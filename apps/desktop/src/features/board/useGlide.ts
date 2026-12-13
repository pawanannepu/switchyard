// Cards that move to another place glide there, so you can follow an agent
// from Working to Needs you instead of looking for it.

import { useLayoutEffect, useRef, type RefObject } from "react";

const MS = 240;

/** Animate the children of `root` with a `data-glide` id from where they were. */
export function useGlide(root: RefObject<HTMLElement | null>, moves: string): void {
  const before = useRef(new Map<string, DOMRect>());
  useLayoutEffect(() => {
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const now = new Map<string, DOMRect>();
    for (const el of root.current?.querySelectorAll<HTMLElement>("[data-glide]") ?? []) {
      const id = el.dataset.glide ?? "";
      const to = el.getBoundingClientRect();
      const from = before.current.get(id);
      now.set(id, to);
      if (still || !from) continue;
      const [x, y] = [from.left - to.left, from.top - to.top];
      if (Math.abs(x) < 2 && Math.abs(y) < 2) continue;
      el.animate([{ transform: `translate(${String(x)}px, ${String(y)}px)` }, { transform: "none" }], {
        duration: MS,
        easing: "cubic-bezier(0.77, 0, 0.175, 1)",
      });
    }
    before.current = now;
  }, [root, moves]);
}
