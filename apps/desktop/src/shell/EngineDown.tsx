// What the app says while it has no engine (spec 0001; spec 0033): across the
// top of a screen that has something to show, and in place of one that hasn't.

import { useEffect, useState } from "react";
import { canRestartEngine, restartEngine } from "../engine/client.ts";
import { useEngineStore } from "../engine/store.ts";
import { diagnosticsHost } from "../features/diagnostics/host.ts";
import { openExport } from "../features/diagnostics/store.ts";
import { strings } from "../strings.ts";
import { Banner, Button, EmptyState, Icon, Spinner } from "../ui/index.ts";

const c = strings.connection;
/** A reconnect usually takes less than this. Then there is nothing to say. */
const PATIENCE_MS = 1500;

/** Whether the engine is away, and has been long enough to mention it. */
export function useEngineAway(): "connecting" | "stopped" | "failed" | "incompatible" | null {
  const state = useEngineStore((s) => s.connection?.state ?? "connecting");
  const [waited, setWaited] = useState(false);
  const connecting = state === "connecting";
  useEffect(() => {
    if (!connecting) return;
    const timer = setTimeout(() => {
      setWaited(true);
    }, PATIENCE_MS);
    return () => {
      clearTimeout(timer);
      setWaited(false);
    };
  }, [connecting]);
  if (state === "connected" || (connecting && !waited)) return null;
  return state;
}

function Actions({ state }: { state: "stopped" | "failed" }) {
  const canExport = diagnosticsHost() !== null;
  return (
    <div className="sy-row">
      {state === "failed" && canExport && (
        <Button
          onClick={(e) => {
            openExport(e.currentTarget);
          }}
        >
          {c.exportDiagnostics}
        </Button>
      )}
      {canRestartEngine && (
        <Button variant="primary" onClick={() => void restartEngine()}>
          {state === "failed" ? c.retry : c.start}
        </Button>
      )}
    </div>
  );
}

const TITLES = { connecting: c.connecting, stopped: c.stopped, failed: c.failed, incompatible: c.incompatible };

export function EngineBanner() {
  const state = useEngineAway();
  if (!state) return null;
  const away = state === "stopped" || state === "failed";
  return (
    <div className="sy-update">
      <Banner tone={away ? "danger" : "warning"} action={away && <Actions state={state} />}>
        {TITLES[state]}
      </Banner>
    </div>
  );
}

export function EngineDown() {
  const state = useEngineAway();
  const message = useEngineStore((s) => s.connection?.message);
  if (!state || state === "connecting") return <EmptyState icon={<Spinner />} title={c.connecting} />;
  const away = state === "stopped" || state === "failed";
  return (
    <EmptyState
      icon={<Icon.Plug size={28} />}
      title={TITLES[state]}
      body={
        <>
          {state === "stopped" ? c.stoppedBody : message}
          {away && !canRestartEngine && ` ${c.restartUnavailable}`}
        </>
      }
      action={away && <Actions state={state} />}
    />
  );
}
