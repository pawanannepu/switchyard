// Inline SVG icons, 16px by default, decorative (aria-hidden) unless labelled.

import type { ReactNode } from "react";

export interface IconProps {
  size?: number;
  /** A label makes the icon meaningful (role img); without one it is hidden. */
  label?: string;
  className?: string;
}

function Svg({ size = 16, label, className, children }: IconProps & { children: ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={className}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true, focusable: false })}
    >
      {children}
    </svg>
  );
}

export const Icon = {
  ArrowUp: (p: IconProps) => (
    <Svg {...p}>
      <path d="M8 13V3.5M4 7l4-4 4 4" />
    </Svg>
  ),
  ArrowDown: (p: IconProps) => (
    <Svg {...p}>
      <path d="M8 3v9.5M4 9l4 4 4-4" />
    </Svg>
  ),
  ArrowRight: (p: IconProps) => (
    <Svg {...p}>
      <path d="M3 8h9.5M9 4l4 4-4 4" />
    </Svg>
  ),
  More: (p: IconProps) => (
    <Svg {...p}>
      <path d="M3.5 8h.01M8 8h.01M12.5 8h.01" strokeWidth={2.4} />
    </Svg>
  ),
  Sidebar: (p: IconProps) => (
    <Svg {...p}>
      <rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2" />
      <path d="M6.25 3v10" />
    </Svg>
  ),
  Cards: (p: IconProps) => (
    <Svg {...p}>
      <rect x="2" y="2.5" width="5" height="4.75" rx="1" />
      <rect x="9" y="2.5" width="5" height="4.75" rx="1" />
      <rect x="2" y="9" width="5" height="4.75" rx="1" />
      <rect x="9" y="9" width="5" height="4.75" rx="1" />
    </Svg>
  ),
  Chart: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2.5 13.5h11M4.5 11V7.5M8 11V3M11.5 11V5.5" />
    </Svg>
  ),
  Copy: (p: IconProps) => (
    <Svg {...p}>
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.5" />
      <path d="M10.5 5.5V4A1.5 1.5 0 009 2.5H4A1.5 1.5 0 002.5 4v5A1.5 1.5 0 004 10.5h1.5" />
    </Svg>
  ),
  Clock: (p: IconProps) => (
    <Svg {...p}>
      <circle cx="8" cy="8" r="5.75" />
      <path d="M8 4.75V8l2.25 1.5" />
    </Svg>
  ),
  Bolt: (p: IconProps) => (
    <Svg {...p}>
      <path d="M9 1.75L3.5 9H8l-1 5.25L12.5 7H8z" />
    </Svg>
  ),
  Eye: (p: IconProps) => (
    <Svg {...p}>
      <path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" />
      <circle cx="8" cy="8" r="2" />
    </Svg>
  ),
  Shield: (p: IconProps) => (
    <Svg {...p}>
      <path d="M8 1.75l5 2v4c0 3.2-2.1 5.4-5 6.5-2.9-1.1-5-3.3-5-6.5v-4z" />
    </Svg>
  ),
  Plus: (p: IconProps) => (
    <Svg {...p}>
      <path d="M8 3v10M3 8h10" />
    </Svg>
  ),
  Close: (p: IconProps) => (
    <Svg {...p}>
      <path d="M4 4l8 8M12 4l-8 8" />
    </Svg>
  ),
  Check: (p: IconProps) => (
    <Svg {...p}>
      <path d="M3 8.5l3 3 7-7" />
    </Svg>
  ),
  Chevron: (p: IconProps) => (
    <Svg {...p}>
      <path d="M6 4l4 4-4 4" />
    </Svg>
  ),
  ChevronDown: (p: IconProps) => (
    <Svg {...p}>
      <path d="M4 6l4 4 4-4" />
    </Svg>
  ),
  Search: (p: IconProps) => (
    <Svg {...p}>
      <circle cx="7" cy="7" r="4.5" />
      <path d="M10.5 10.5L14 14" />
    </Svg>
  ),
  Folder: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2 4.5A1.5 1.5 0 013.5 3h3l1.5 1.5h4.5A1.5 1.5 0 0114 6v5.5a1.5 1.5 0 01-1.5 1.5h-9A1.5 1.5 0 012 11.5z" />
    </Svg>
  ),
  Board: (p: IconProps) => (
    <Svg {...p}>
      <rect x="2" y="2.5" width="5" height="11" rx="1" />
      <rect x="9" y="2.5" width="5" height="6" rx="1" />
    </Svg>
  ),
  Inbox: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2 9l1.8-5.2A1 1 0 014.7 3h6.6a1 1 0 01.9.8L14 9v3.5a1 1 0 01-1 1H3a1 1 0 01-1-1z" />
      <path d="M2 9h3.5l1 1.5h3l1-1.5H14" />
    </Svg>
  ),
  History: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2.5 8a5.5 5.5 0 105.5-5.5A5.6 5.6 0 004 4.3" />
      <path d="M2.5 2.5v2.5H5M8 5v3l2 1.5" />
    </Svg>
  ),
  Settings: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2 5h6.5M12.5 5H14M2 11h1.5M7.5 11H14" />
      <circle cx="10.5" cy="5" r="1.9" />
      <circle cx="5.5" cy="11" r="1.9" />
    </Svg>
  ),
  Terminal: (p: IconProps) => (
    <Svg {...p}>
      <rect x="1.5" y="2.5" width="13" height="11" rx="1.5" />
      <path d="M4.5 6.5L6.5 8l-2 1.5M8 10h3" />
    </Svg>
  ),
  Diff: (p: IconProps) => (
    <Svg {...p}>
      <path d="M5 2v7M1.5 5.5h7M8 13.5h6.5" />
    </Svg>
  ),
  Branch: (p: IconProps) => (
    <Svg {...p}>
      <circle cx="4.5" cy="3.5" r="1.5" />
      <circle cx="4.5" cy="12.5" r="1.5" />
      <circle cx="11.5" cy="5.5" r="1.5" />
      <path d="M4.5 5v6M11.5 7c0 2.5-3 3-7 4" />
    </Svg>
  ),
  Merge: (p: IconProps) => (
    <Svg {...p}>
      <circle cx="4.5" cy="3.5" r="1.5" />
      <circle cx="4.5" cy="12.5" r="1.5" />
      <circle cx="11.5" cy="10.5" r="1.5" />
      <path d="M4.5 5v6M4.5 5c0 3 3 5.5 5.5 5.5" />
    </Svg>
  ),
  Trash: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4" />
    </Svg>
  ),
  Stop: (p: IconProps) => (
    <Svg {...p}>
      <rect x="4" y="4" width="8" height="8" rx="1" />
    </Svg>
  ),
  Play: (p: IconProps) => (
    <Svg {...p}>
      <path d="M5 3.5v9l7-4.5z" />
    </Svg>
  ),
  Pause: (p: IconProps) => (
    <Svg {...p}>
      <path d="M5.5 3.5v9M10.5 3.5v9" />
    </Svg>
  ),
  Restart: (p: IconProps) => (
    <Svg {...p}>
      <path d="M13 8a5 5 0 11-1.5-3.5M13 2.5V5h-2.5" />
    </Svg>
  ),
  Editor: (p: IconProps) => (
    <Svg {...p}>
      <path d="M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5" />
    </Svg>
  ),
  Comment: (p: IconProps) => (
    <Svg {...p}>
      <path d="M2.5 3.5h11v7.5H7l-3 2.5V11H2.5z" />
    </Svg>
  ),
  Alert: (p: IconProps) => (
    <Svg {...p}>
      <path d="M8 2L1.5 13.5h13z" />
      <path d="M8 6.5v3M8 11.5v.01" />
    </Svg>
  ),
  Keyboard: (p: IconProps) => (
    <Svg {...p}>
      <rect x="1.75" y="4" width="12.5" height="8" rx="1.5" />
      <path d="M4.5 6.75h.01M7 6.75h.01M9.5 6.75h.01M12 6.75h-.01M5.5 9.5h5" />
    </Svg>
  ),
  Info: (p: IconProps) => (
    <Svg {...p}>
      <circle cx="8" cy="8" r="6" />
      <path d="M8 7.5v3.5M8 5v.01" />
    </Svg>
  ),
  BellOff: (p: IconProps) => (
    <Svg {...p}>
      <path d="M4 7a4 4 0 017-2.6M12 8v3l1.5 1.5H5M2 2l12 12M6.5 13.5a1.5 1.5 0 003 0" />
    </Svg>
  ),
  Agent: (p: IconProps) => (
    <Svg {...p}>
      <rect x="3" y="5" width="10" height="8" rx="2" />
      <path d="M8 2.5V5M6 9h.01M10 9h.01" />
    </Svg>
  ),
  Compare: (p: IconProps) => (
    <Svg {...p}>
      <rect x="1.5" y="2.5" width="5.5" height="11" rx="1" />
      <rect x="9" y="2.5" width="5.5" height="11" rx="1" />
    </Svg>
  ),
  External: (p: IconProps) => (
    <Svg {...p}>
      <path d="M9 2.5h4.5V7M13.5 2.5L7.5 8.5M12 9.5v3.5a1 1 0 01-1 1H3.5a1 1 0 01-1-1V5a1 1 0 011-1H7" />
    </Svg>
  ),
  Template: (p: IconProps) => (
    <Svg {...p}>
      <rect x="2.5" y="2" width="11" height="12" rx="1.5" />
      <path d="M5 5.5h6M5 8h6M5 10.5h3.5" />
    </Svg>
  ),
  Plug: (p: IconProps) => (
    <Svg {...p}>
      <path d="M6 1.5v3M10 1.5v3M4 4.5h8v3a4 4 0 01-8 0zM8 11.5v3" />
    </Svg>
  ),
  Key: (p: IconProps) => (
    <Svg {...p}>
      <circle cx="5" cy="10.5" r="3" />
      <path d="M7.2 8.3L13.5 2M11 4.5l1.5 1.5" />
    </Svg>
  ),
};
