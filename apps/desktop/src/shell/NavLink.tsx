// A row of the sidebar that goes somewhere, with an optional count.

import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { Badge } from "../ui/index.ts";

export function NavLink({
  to,
  icon,
  label,
  count = 0,
  countLabel,
}: {
  to: string;
  icon: ReactNode;
  label: string;
  count?: number;
  /** The count in words. */
  countLabel?: string;
}) {
  return (
    <Link to={to} className="sy-nav-link" activeOptions={{ exact: to === "/" }}>
      {icon}
      <span className="sy-truncate">{label}</span>
      {count > 0 && (
        <>
          <span className="sy-spacer" />
          <Badge count={count} label={countLabel ?? String(count)} tone="waiting" />
        </>
      )}
    </Link>
  );
}
