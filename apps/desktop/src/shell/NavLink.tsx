// A sidebar navigation link with an optional count badge.

import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";

export function NavLink({ to, icon, label, count }: { to: string; icon: ReactNode; label: string; count?: number }) {
  return (
    <Link to={to} className="sy-nav-link" activeOptions={{ exact: to === "/" }}>
      {icon}
      <span>{label}</span>
      {count !== undefined && count > 0 && (
        <span className="sy-nav-count" aria-label={String(count)}>
          {count}
        </span>
      )}
    </Link>
  );
}
