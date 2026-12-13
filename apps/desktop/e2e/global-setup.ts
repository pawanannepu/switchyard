// Starts a devtools engine and `sy-devbridge` in a throwaway data dir, then
// hands the bridge's port and token to the tests through the environment.
// Playwright drives the Vite build in WebKit; the page connects with
// `?bridge=<port>&token=<token>` (see src/engine/client.ts).

import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as sleep } from "node:timers/promises";
import { createEngineClient, webSocketTransport } from "@switchyard/protocol";

const root = resolve(import.meta.dirname, "../../..");
// Where the build below puts its binaries: cargo honours this variable too.
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const bin = (name: string) => join(target, "debug", name);
const STARTUP_TIMEOUT_MS = 30_000;

/** What the tests read from `process.env`. */
export const BRIDGE_ENV = { port: "SY_E2E_BRIDGE_PORT", token: "SY_E2E_BRIDGE_TOKEN" } as const;
/** A second bridge on an empty data dir: no engine, so it reports `stopped`. */
export const STOPPED_BRIDGE_ENV = { port: "SY_E2E_STOPPED_BRIDGE_PORT", token: "SY_E2E_STOPPED_BRIDGE_TOKEN" } as const;

function stop(child: ChildProcess | undefined) {
  if (child?.exitCode === null) child.kill("SIGTERM");
}

async function waitFor(check: () => boolean, what: string) {
  const deadline = Date.now() + STARTUP_TIMEOUT_MS;
  while (!check()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await sleep(50);
  }
}

function readBridgeLine(bridge: ChildProcess): Promise<{ port: number; token: string }> {
  const stdout = bridge.stdout;
  if (!stdout) return Promise.reject(new Error("sy-devbridge has no stdout"));
  return new Promise((resolveLine, reject) => {
    const lines = createInterface({ input: stdout });
    const timer = setTimeout(() => {
      reject(new Error("sy-devbridge printed no port line"));
    }, STARTUP_TIMEOUT_MS);
    lines.once("line", (line) => {
      clearTimeout(timer);
      lines.close();
      const parsed: unknown = JSON.parse(line);
      if (
        typeof parsed === "object" &&
        parsed !== null &&
        "port" in parsed &&
        "token" in parsed &&
        typeof parsed.port === "number" &&
        typeof parsed.token === "string"
      ) {
        resolveLine({ port: parsed.port, token: parsed.token });
      } else {
        reject(new Error(`unexpected sy-devbridge line: ${line}`));
      }
    });
    bridge.once("exit", (code) => {
      reject(new Error(`sy-devbridge exited early with ${String(code)}`));
    });
  });
}

/** Mark first run setup as done, so its dialog doesn't cover the app in every test. */
async function skipOnboarding(port: number, token: string) {
  const client = createEngineClient(
    webSocketTransport(`ws://127.0.0.1:${String(port)}/?token=${encodeURIComponent(token)}`),
  );
  let connected = false;
  client.on("host.connection", (c) => {
    connected = c.state === "connected";
  });
  await waitFor(() => connected, "the bridge to reach the engine");
  // The generated type says object, but the engine takes any JSON value.
  await client.call("setting.set", { key: "onboarding.done", value: true as never });
  client.close();
}

export default async function globalSetup() {
  // sy-signal and sy-fake-agent sit beside switchyardd, where the devtools engine looks for them.
  execFileSync(
    "cargo",
    [
      "build",
      "-q",
      "-p",
      "sy-daemon",
      "-p",
      "sy-devbridge",
      "-p",
      "sy-signal",
      "-p",
      "sy-fake-agent",
      "--features",
      "sy-daemon/devtools",
    ],
    {
      cwd: root,
      stdio: "inherit",
    },
  );

  // Short on purpose: macOS caps socket paths at 104 bytes.
  const dataDir = mkdtempSync("/tmp/sy-");
  const emptyDir = mkdtempSync("/tmp/sy-");
  // `inherit`: the engine skips your login shell, so the tests don't depend on it.
  const env = { ...process.env, SWITCHYARD_DATA_DIR: dataDir, SWITCHYARD_LOGIN_ENV: "inherit" };
  let engine: ChildProcess | undefined;
  let bridge: ChildProcess | undefined;
  let stoppedBridge: ChildProcess | undefined;
  const teardown = () => {
    stop(stoppedBridge);
    stop(bridge);
    stop(engine);
    rmSync(dataDir, { recursive: true, force: true });
    rmSync(emptyDir, { recursive: true, force: true });
  };

  try {
    engine = spawn(bin("switchyardd"), [], { env, stdio: ["ignore", "ignore", "inherit"] });
    await waitFor(() => existsSync(join(dataDir, "engine.sock")), "the engine socket");

    bridge = spawn(bin("sy-devbridge"), [], { env, stdio: ["ignore", "pipe", "inherit"] });
    const { port, token } = await readBridgeLine(bridge);
    process.env[BRIDGE_ENV.port] = String(port);
    process.env[BRIDGE_ENV.token] = token;
    await skipOnboarding(port, token);

    stoppedBridge = spawn(bin("sy-devbridge"), [], {
      env: { ...env, SWITCHYARD_DATA_DIR: emptyDir },
      stdio: ["ignore", "pipe", "inherit"],
    });
    const stopped = await readBridgeLine(stoppedBridge);
    process.env[STOPPED_BRIDGE_ENV.port] = String(stopped.port);
    process.env[STOPPED_BRIDGE_ENV.token] = stopped.token;
  } catch (error) {
    teardown();
    throw error;
  }
  return teardown;
}
