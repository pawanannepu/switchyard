import { expect, test, type Page } from "@playwright/test";
import { strings } from "../src/strings.ts";
import { BRIDGE_ENV, STOPPED_BRIDGE_ENV } from "./global-setup.ts";

interface BridgeEnv {
  port: string;
  token: string;
}

function bridgeQuery(which: BridgeEnv = BRIDGE_ENV): string {
  const port = process.env[which.port];
  const token = process.env[which.token];
  if (!port || !token) throw new Error("global setup did not start the dev bridge");
  return `?bridge=${port}&token=${encodeURIComponent(token)}`;
}

async function openApp(page: Page, which: BridgeEnv = BRIDGE_ENV) {
  await page.goto(`/${bridgeQuery(which)}`);
  await expect(page.getByRole("heading", { level: 1, name: strings.ui.shell.board })).toBeVisible();
}

function mainNav(page: Page) {
  return page.getByRole("navigation", { name: strings.nav.main });
}

/** Open Settings and return its engine section (state, version, diagnostics). */
async function openEngineSection(page: Page) {
  await mainNav(page).getByRole("link", { name: strings.ui.shell.settings }).click();
  return page.getByRole("region", { name: strings.connection.heading, exact: true });
}

test("shows the engine's hello reply once connected through the bridge", async ({ page }) => {
  await openApp(page);
  const section = await openEngineSection(page);
  await expect(section.getByRole("status")).toHaveText(strings.connection.connected);
  await expect(section.getByTestId("engine-version")).toHaveText(/^\d+\.\d+\.\d+/);
  // `PROTOCOL` in crates/sy-protocol/src/lib.rs (update this when the minor is raised).
  await expect(section.getByTestId("engine-protocol")).toHaveText("1.3");
  await expect(section.getByTestId("engine-pid")).toHaveText(/^\d+$/);
});

test("reaches the load check from the keyboard", async ({ page }) => {
  await openApp(page);
  const nav = mainNav(page);
  const link = nav.getByRole("link", { name: strings.nav.loadCheck });
  // On macOS, WebKit's plain Tab skips links (unless full keyboard navigation
  // is on); Option+Tab is the built in way to reach them, so press that.
  await nav.getByRole("link", { name: strings.ui.shell.settings }).focus();
  await page.keyboard.press("Alt+Tab");
  await expect(link).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: strings.load.heading })).toBeVisible();
});

test("opens the export dialog from Settings while the engine is stopped, shows the files and a log, and cancels", async ({
  page,
}) => {
  // The dev bridge has no app host, so a devtools build takes a stand in host from the page.
  await page.addInitScript(() => {
    const files = [
      { path: "README.txt", bytes: 900, fixed: true },
      { path: "system.json", bytes: 300, fixed: true },
      { path: "logs/engine.log", bytes: 64, fixed: false },
    ];
    // This runs in the page (DOM types aren't in the e2e project), so set it untyped.
    (globalThis as unknown as Record<string, unknown>).__SY_DIAGNOSTICS_HOST__ = {
      takeRequest: () => Promise.resolve(false),
      prepare: (requestId: string) =>
        Promise.resolve({
          request_id: requestId,
          id: "e2e",
          created_at: "2026-11-28T10:15:30Z",
          engine: { included: false, reason: "not running" },
          files,
          left_out: [],
          skipped: [],
        }),
      read: () =>
        Promise.resolve({
          text: "2026-11-28T10:15:30.123Z  INFO switchyardd: engine started\n",
          next_offset: null,
          total_bytes: 64,
        }),
      save: () => Promise.resolve(null),
      reveal: () => Promise.resolve(),
      discard: () => Promise.resolve(),
      onOpen: () => () => undefined,
    };
  });
  await openApp(page, STOPPED_BRIDGE_ENV);
  const section = await openEngineSection(page);
  await expect(section.getByRole("status")).toHaveText(strings.connection.stopped);
  const exportButton = section.getByRole("button", { name: strings.connection.exportDiagnostics });
  await exportButton.click();

  const dialog = page.getByRole("dialog", { name: strings.diagnostics.title });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("checkbox", { name: /README\.txt/ })).toBeDisabled();
  await expect(dialog.getByRole("checkbox", { name: /logs\/engine\.log/ })).toBeChecked();
  await dialog.getByRole("button", { name: `${strings.diagnostics.view} logs/engine.log` }).click();
  await expect(dialog.getByTestId("bundle-viewer")).toContainText("engine started");

  await dialog.getByRole("button", { name: strings.diagnostics.cancel }).click();
  await expect(dialog).toBeHidden();
  await expect(exportButton).toBeFocused();
});
