// A daemon's environment-include settings (#2061 M6a1): whether it sources a shell script before
// it starts a session, which script, and how long that may take. The three are saved together; the
// fields show what the daemon answered, so a timeout it clamped reads back as it kept it.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Switch } from "react-native-paper";
import type { DaemonId, DaemonSettings } from "@micold/protocol";
import { AppButton, AppText, AppTextField } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";

export function EnvIncludeSettings({ daemon, settings, onSaved }: { daemon: DaemonId; settings: DaemonSettings; onSaved: (settings: DaemonSettings) => void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [enabled, setEnabled] = useState(settings.envIncludeEnabled);
  const [path, setPath] = useState(settings.envIncludeScriptPath);
  const [timeout, setTimeoutText] = useState(String(settings.envIncludeTimeoutSecs));
  const { busy, failure, run } = useRequest();
  // What the daemon holds now (its answer, or another client's change) replaces the fields.
  useEffect(() => {
    setEnabled(settings.envIncludeEnabled);
    setPath(settings.envIncludeScriptPath);
    setTimeoutText(String(settings.envIncludeTimeoutSecs));
  }, [settings.envIncludeEnabled, settings.envIncludeScriptPath, settings.envIncludeTimeoutSecs]);
  const typed = /^\d+$/.test(timeout.trim()) ? Number(timeout.trim()) : undefined;
  // A disabled include never uses the timeout, so a bad one must not block turning it off.
  const invalid = enabled && typed === undefined;
  const seconds = typed ?? settings.envIncludeTimeoutSecs;
  const unchanged = enabled === settings.envIncludeEnabled && path === settings.envIncludeScriptPath && seconds === settings.envIncludeTimeoutSecs;
  const save = () => {
    if (invalid) return;
    run(() => orchestrator.updateSettings(daemon, { envIncludeEnabled: enabled, envIncludeScriptPath: path, envIncludeTimeoutSecs: seconds }), onSaved);
  };
  return (
    <View testID={`settings-env-include-${daemon}`} style={{ gap: spacing.xs }}>
      <AppText role="bodyStrong">{t("settings.envInclude.title")}</AppText>
      <AppText role="caption" tone="muted">{t("settings.envInclude.hint")}</AppText>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1 }}>
          <AppText>
            {t("settings.envInclude.enabled")}
          </AppText>
        </View>
        <Switch value={enabled} disabled={busy} onValueChange={setEnabled} accessibilityLabel={t("settings.envInclude.enabled")} />
      </View>
      <AppTextField label={t("settings.envInclude.path")} value={path} onChangeText={setPath} autoCapitalize="none" autoCorrect={false} disabled={busy || !enabled} />
      <AppTextField label={t("settings.envInclude.timeout")} value={timeout} onChangeText={setTimeoutText} keyboardType="number-pad" error={invalid ? t("settings.envInclude.timeoutInvalid") : undefined} helper={t("settings.envInclude.timeoutHint")} disabled={busy || !enabled} />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <AppButton label={t("settings.save")} emphasis="tonal" disabled={busy || unchanged || invalid} onPress={save} accessibilityLabel={t("settings.envInclude.save")} />
      </View>
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.saveFailed", { reason: t(failure) })}
        </AppText>
      ) : null}
    </View>
  );
}
