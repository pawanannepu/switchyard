// Settings (spec 0006 and later features): theme, and the engine status.

import { Home } from "../../screens/Home.tsx";
import { HandoffSettings } from "../workspace/handoff.tsx";
import { LimitSettings } from "./LimitSettings.tsx";
import { UpdateSettings } from "./updates.tsx";
import { NotificationSettings } from "./NotificationSettings.tsx";
import { saveSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { Select, toastError } from "../../ui/index.ts";
import { THEME_SETTING, useThemeStore, type ThemePreference } from "../../ui/theme.ts";

export function SettingsScreen() {
  const t = strings.ui.theme;
  const preference = useThemeStore((s) => s.preference);
  return (
    <div className="sy-screen">
      <header className="sy-screen-header">
        <h1>{strings.ui.shell.settings}</h1>
      </header>
      <div className="sy-screen-body">
        <div className="sy-content sy-stack" style={{ gap: "var(--sy-space-6)" }}>
          <section className="sy-stack" aria-labelledby="settings-appearance">
            <h2 id="settings-appearance">{t.label}</h2>
            <div style={{ maxWidth: 260 }}>
              <Select
                label={t.label}
                hideLabel
                value={preference}
                options={[
                  { value: "system", label: t.system },
                  { value: "light", label: t.light },
                  { value: "dark", label: t.dark },
                ]}
                onChange={(e) => {
                  saveSetting(THEME_SETTING, e.target.value as ThemePreference).catch((err: unknown) => {
                    toastError(t.label, err);
                  });
                }}
              />
            </div>
          </section>
          <NotificationSettings />
          <HandoffSettings />
          <LimitSettings />
          <UpdateSettings />
          <Home />
        </div>
      </div>
    </div>
  );
}
