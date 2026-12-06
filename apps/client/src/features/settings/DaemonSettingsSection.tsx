// One daemon's settings (#2061 M5d): the switches read from the daemon, each saved as it is flipped;
// the switch shows what the daemon answered, so a refused save (`io_failed`) leaves it where it was.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Switch, Text, useTheme } from "react-native-paper";
import type { Daemon, DaemonSettings, Project, SettingsChange } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";
import { useRequest } from "../projects/useRequest";
import { EnvIncludeSettings } from "./EnvIncludeSettings";
import { GithubTokens } from "./GithubTokens";
import { JiraTokens } from "./JiraTokens";
import { LabelMappingEditor } from "./LabelMappingEditor";
import { PromptTemplateField } from "./PromptTemplateField";
import { StartupScript } from "./StartupScript";
import { DaemonEnvAllowlist } from "./DaemonEnvAllowlist";

type Switches = Exclude<keyof SettingsChange, "defaultPromptTemplate" | "envIncludeEnabled" | "envIncludeScriptPath" | "envIncludeTimeoutSecs">;
const SWITCHES: readonly (readonly [Switches, MessageId])[] = [
  ["pullRequests", "settings.pullRequests"],
  ["githubIssues", "settings.githubIssues"],
  ["jira", "settings.jira"],
  ["worktreeGuard", "settings.worktreeGuard"],
  ["notifications", "settings.notifications"],
  ["saveTerminalHistory", "settings.saveTerminalHistory"],
];

export function DaemonSettingsSection({ daemon, projects }: { daemon: Daemon; projects: Project[] }) {
  const t = useT();
  const theme = useTheme();
  const { orchestrator } = useApi();
  const [settings, setSettings] = useState<DaemonSettings | undefined>();
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const { busy, failure, run } = useRequest();
  useEffect(() => {
    let current = true;
    setSettings(undefined);
    setLoadFailure(null);
    orchestrator.getSettings(daemon.id).then(
      (s) => current && setSettings(s),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon.id]);
  const flip = (key: Switches, value: boolean) => run(() => orchestrator.updateSettings(daemon.id, { [key]: value }), setSettings);
  return (
    <View testID={`settings-daemon-${daemon.id}`} style={{ gap: spacing.sm }}>
      <Text variant="titleMedium" accessibilityRole="header">
        {daemon.name}
      </Text>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {settings ? (
        <>
          {SWITCHES.map(([key, label]) => (
            <View key={key} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
              <Text variant="bodyMedium" style={{ flex: 1 }}>
                {t(label)}
              </Text>
              {key === "pullRequests" && !settings.pullRequests ? (
                <Text testID="settings-pr-off" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
                  {t("review.prOff")}
                </Text>
              ) : null}
              <Switch value={settings[key]} disabled={busy} onValueChange={(v) => flip(key, v)} accessibilityLabel={t(label)} />
            </View>
          ))}
          <Text variant="bodySmall">{t("settings.defaultProvider", { provider: settings.defaultProvider })}</Text>
          {failure ? (
            <Text accessibilityRole="alert" variant="bodySmall">
              {t("settings.saveFailed", { reason: t(failure) })}
            </Text>
          ) : null}
        </>
      ) : null}
      {settings ? <PromptTemplateField daemon={daemon.id} saved={settings.defaultPromptTemplate} onSaved={setSettings} /> : null}
      {settings ? <EnvIncludeSettings daemon={daemon.id} settings={settings} onSaved={setSettings} /> : null}
      <StartupScript key={daemon.id} daemon={daemon.id} />
      <DaemonEnvAllowlist key={`env-${daemon.id}`} daemon={daemon.id} name={daemon.name} />
      <GithubTokens daemon={daemon.id} />
      <LabelMappingEditor daemon={daemon.id} />
      {settings?.jira ? <JiraTokens daemon={daemon.id} projects={projects} /> : null}
    </View>
  );
}
