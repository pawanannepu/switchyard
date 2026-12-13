import type { HostConnection } from "@switchyard/protocol";
import { canRestartEngine, restartEngine } from "../engine/client.ts";
import { useEngineStore } from "../engine/store.ts";
import { diagnosticsHost } from "../features/diagnostics/host.ts";
import { openExport } from "../features/diagnostics/store.ts";
import { strings } from "../strings.ts";
import { Button, SettingsGroup } from "../ui/index.ts";

const s = strings.connection;

function stateLabel(connection: HostConnection | null): string {
  switch (connection?.state) {
    case undefined:
    case "connecting":
      return s.connecting;
    case "connected":
      return s.connected;
    case "stopped":
      return s.stopped;
    case "failed":
      return s.failed;
    case "incompatible":
      return s.incompatible;
  }
}

export function Home() {
  const connection = useEngineStore((state) => state.connection);
  const info = useEngineStore((state) => state.info);
  const hello = connection?.hello;
  const canAct = connection?.state === "stopped" || connection?.state === "failed";
  const canExport = canAct && diagnosticsHost() !== null;

  return (
    <SettingsGroup id="engine-heading" title={s.heading}>
      <div className="sy-setting">
        <div className="sy-setting-text">
          <p
            className="sy-engine-state"
            data-state={connection?.state ?? "connecting"}
            role="status"
            aria-live="polite"
          >
            <span className="sy-engine-dot" aria-hidden="true" />
            {stateLabel(connection)}
          </p>
          {connection?.message && <p className="sy-field-hint">{connection.message}</p>}
          {canAct && !canRestartEngine && <p className="sy-field-hint">{s.restartUnavailable}</p>}
        </div>
        {canExport && (
          <Button
            onClick={(event) => {
              openExport(event.currentTarget);
            }}
          >
            {s.exportDiagnostics}
          </Button>
        )}
        {canAct && canRestartEngine && (
          <Button variant="primary" onClick={() => void restartEngine()}>
            {connection.state === "failed" ? s.retry : s.restart}
          </Button>
        )}
      </div>
      {hello && (
        <dl className="sy-facts">
          <dt>{s.version}</dt>
          <dd data-testid="engine-version">{hello.engine_version}</dd>
          <dt>{s.protocol}</dt>
          <dd data-testid="engine-protocol">
            {hello.protocol.major}.{hello.protocol.minor}
          </dd>
          <dt>{s.pid}</dt>
          <dd data-testid="engine-pid">{hello.pid}</dd>
          {info && (
            <>
              <dt>{s.running}</dt>
              <dd>{info.running_agents}</dd>
            </>
          )}
        </dl>
      )}
      {canAct && connection.logs_dir && (
        <p className="sy-muted">
          {s.logs}: <code>{connection.logs_dir}</code> (<code>engine.log</code>, <code>engine.stderr.log</code>)
        </p>
      )}
    </SettingsGroup>
  );
}
