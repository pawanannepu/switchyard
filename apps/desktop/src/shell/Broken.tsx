// What a screen shows when it can't: it broke, or there is no such place.

import type { ErrorComponentProps } from "@tanstack/react-router";
import { useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { errorText } from "../features/work/errors.ts";
import { log } from "../log.ts";
import { strings } from "../strings.ts";
import { Button, EmptyState, Icon } from "../ui/index.ts";
import { Toolbar } from "./Toolbar.tsx";

const s = strings.ui.broken;

/** A screen threw while it was drawn. The agents know nothing of it. */
export function Broken({ error, reset }: ErrorComponentProps) {
  const navigate = useNavigate();
  useEffect(() => {
    log.error("a screen broke", error);
  }, [error]);
  return (
    <div className="sy-screen">
      <Toolbar title={s.title} />
      <EmptyState
        icon={<Icon.Alert size={28} />}
        title={s.heading}
        body={
          <>
            {s.body}
            <code className="sy-broken">{errorText(error)}</code>
          </>
        }
        action={
          <div className="sy-row">
            <Button onClick={() => void navigate({ to: "/" })}>{s.toBoard}</Button>
            <Button variant="primary" onClick={reset}>
              {s.again}
            </Button>
          </div>
        }
      />
    </div>
  );
}

/** A place that an older or a newer version of the app knows. */
export function NotFound() {
  const navigate = useNavigate();
  return (
    <div className="sy-screen">
      <Toolbar title={s.missingTitle} />
      <EmptyState
        icon={<Icon.Search size={28} />}
        title={s.missing}
        action={
          <Button variant="primary" onClick={() => void navigate({ to: "/" })}>
            {s.toBoard}
          </Button>
        }
      />
    </div>
  );
}
