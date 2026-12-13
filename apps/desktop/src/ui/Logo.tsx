// The switchyard mark: two tracks, and a route that switches between them. In
// the text's own color, because color in the app means status. The drawings the
// app icon is made from are in `src-tauri/icons/source/`.

import { strings } from "../strings.ts";

const MARK =
  "M0 0H13.387A31.5 31.5 0 0 1 35.661 9.226L75.774 49.339A12.5 12.5 0 0 0 84.613 53H98V72H84.613A31.5 31.5 0 0 1 62.339 62.774L22.226 22.661A12.5 12.5 0 0 0 13.387 19H0ZM35.627 0H98V19H54.627ZM0 53H43.373L62.373 72H0Z";

/** The mark with the name beside it. `size` is the mark's height. */
export function Logo({ size = 16 }: { size?: number }) {
  return (
    <span className="sy-logo">
      <svg width={(size * 98) / 72} height={size} viewBox="0 0 98 72" fill="currentColor" aria-hidden focusable={false}>
        <path d={MARK} />
      </svg>
      {strings.ui.common.appName}
    </span>
  );
}
