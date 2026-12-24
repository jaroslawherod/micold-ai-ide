// A daemon's environment-include settings (#2061 M6a1): whether it sources a shell script before
// it starts a session, which script, and how long that may take. The three are saved together; the
// fields show what the daemon answered, so a timeout it clamped reads back as it kept it.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Switch, Text, TextInput } from "react-native-paper";
import type { DaemonId, DaemonSettings } from "@micold/protocol";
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
      <Text variant="titleSmall">{t("settings.envInclude.title")}</Text>
      <Text variant="bodySmall">{t("settings.envInclude.hint")}</Text>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="bodyMedium" style={{ flex: 1 }}>
          {t("settings.envInclude.enabled")}
        </Text>
        <Switch value={enabled} disabled={busy} onValueChange={setEnabled} accessibilityLabel={t("settings.envInclude.enabled")} />
      </View>
      <TextInput
        label={t("settings.envInclude.path")}
        accessibilityLabel={t("settings.envInclude.path")}
        value={path}
        onChangeText={setPath}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy || !enabled}
      />
      <TextInput
        label={t("settings.envInclude.timeout")}
        accessibilityLabel={t("settings.envInclude.timeout")}
        value={timeout}
        onChangeText={setTimeoutText}
        keyboardType="number-pad"
        error={invalid}
        disabled={busy || !enabled}
      />
      {invalid ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.envInclude.timeoutInvalid")}
        </Text>
      ) : (
        <Text variant="bodySmall">{t("settings.envInclude.timeoutHint")}</Text>
      )}
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button compact disabled={busy || unchanged || invalid} onPress={save} accessibilityLabel={t("settings.envInclude.save")}>
          {t("settings.save")}
        </Button>
      </View>
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.saveFailed", { reason: t(failure) })}
        </Text>
      ) : null}
    </View>
  );
}
