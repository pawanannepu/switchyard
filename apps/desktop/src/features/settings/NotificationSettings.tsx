// Global notification switches (spec 0009, AC-6).

import { isBoolean } from "../../engine/guards.ts";
import { saveSetting, useSetting } from "../../engine/settings.ts";
import { strings } from "../../strings.ts";
import { SettingRow, SettingsGroup, Switch, toastError } from "../../ui/index.ts";

const t = strings.work.notifications;

function SettingSwitch({ setting, label, disabled = false }: { setting: string; label: string; disabled?: boolean }) {
  const value = useSetting(setting, isBoolean);
  return (
    <SettingRow label={label}>
      {(id) => (
        <Switch
          id={id}
          label={label}
          showLabel={false}
          checked={value !== false}
          disabled={disabled}
          onChange={(on) => {
            saveSetting(setting, on).catch((e: unknown) => {
              toastError(label, e);
            });
          }}
        />
      )}
    </SettingRow>
  );
}

export function NotificationSettings() {
  const enabled = useSetting("notifications.enabled", isBoolean) !== false;
  return (
    <SettingsGroup id="settings-notifications" title={t.heading} intro={t.intro}>
      <SettingSwitch setting="notifications.enabled" label={t.enabled} />
      <SettingSwitch setting="notifications.approval" label={t.approval} disabled={!enabled} />
      <SettingSwitch setting="notifications.waiting_input" label={t.waiting} disabled={!enabled} />
      <SettingSwitch setting="notifications.finished" label={t.finished} disabled={!enabled} />
      <SettingSwitch setting="notifications.failed" label={t.failed} disabled={!enabled} />
    </SettingsGroup>
  );
}
