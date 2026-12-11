// Global notification switches (spec 0009, AC-6).

import { isBoolean } from "../../engine/guards.ts";
import { saveSetting, useSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { Switch, toastError } from "../../ui/index.ts";

const t = strings.work.notifications;

function SettingSwitch({ setting, label, disabled = false }: { setting: string; label: string; disabled?: boolean }) {
  const value = useSetting(setting, isBoolean);
  return (
    <Switch
      label={label}
      checked={value !== false}
      disabled={disabled}
      onChange={(on) => {
        saveSetting(setting, on).catch((e: unknown) => {
          toastError(label, e);
        });
      }}
    />
  );
}

export function NotificationSettings() {
  const enabled = useSetting("notifications.enabled", isBoolean) !== false;
  return (
    <section className="sy-stack" aria-labelledby="settings-notifications">
      <h2 id="settings-notifications">{t.heading}</h2>
      <p className="sy-muted">{t.intro}</p>
      <SettingSwitch setting="notifications.enabled" label={t.enabled} />
      <div className="sy-stack" style={{ paddingLeft: "var(--sy-space-5)", gap: "var(--sy-space-2)" }}>
        <SettingSwitch setting="notifications.waiting_input" label={t.waiting} disabled={!enabled} />
        <SettingSwitch setting="notifications.approval" label={t.approval} disabled={!enabled} />
        <SettingSwitch setting="notifications.finished" label={t.finished} disabled={!enabled} />
        <SettingSwitch setting="notifications.failed" label={t.failed} disabled={!enabled} />
      </div>
    </section>
  );
}
