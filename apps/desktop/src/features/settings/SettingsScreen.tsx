// Settings (spec 0006 and later features), in groups, as in System Settings.

import { Home } from "../../screens/Home.tsx";
import { saveSetting } from "../../engine/settings.ts";
import { Toolbar } from "../../shell/Toolbar.tsx";
import { strings } from "../../strings.ts";
import { Segmented, SettingsGroup, SettingsPage, toastError } from "../../ui/index.ts";
import { THEME_SETTING, useThemeStore } from "../../ui/theme.ts";
import { HandoffSettings } from "../workspace/handoff.tsx";
import { LimitSettings } from "./LimitSettings.tsx";
import { NotificationSettings } from "./NotificationSettings.tsx";
import { UpdateSettings } from "./updates.tsx";

const t = strings.ui.theme;
const s = strings.ui.shell;

function ThemeSettings() {
  const preference = useThemeStore((st) => st.preference);
  return (
    <SettingsGroup id="settings-appearance" title={t.heading}>
      <div className="sy-setting">
        <span className="sy-setting-text">{t.label}</span>
        <Segmented
          label={t.label}
          selected={preference}
          onSelect={(id) => {
            saveSetting(THEME_SETTING, id).catch((err: unknown) => {
              toastError(t.label, err);
            });
          }}
          segments={[
            { id: "system", label: t.system },
            { id: "light", label: t.light },
            { id: "dark", label: t.dark },
          ]}
        />
      </div>
    </SettingsGroup>
  );
}

export function SettingsScreen() {
  return (
    <div className="sy-screen">
      <Toolbar title={s.settings} />
      <SettingsPage
        label={s.settingsIndex}
        index={[
          ["settings-appearance", t.heading],
          ["settings-notifications", strings.work.notifications.heading],
          ["settings-handoff", strings.work.handoff.heading],
          ["settings-limits", strings.work.limits.heading],
          ["settings-updates", strings.work.updates.heading],
          ["engine-heading", strings.connection.heading],
        ]}
      >
        <ThemeSettings />
        <NotificationSettings />
        <HandoffSettings />
        <LimitSettings />
        <UpdateSettings />
        <Home />
      </SettingsPage>
    </div>
  );
}
