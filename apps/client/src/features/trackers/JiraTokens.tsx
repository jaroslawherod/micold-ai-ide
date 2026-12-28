// Each project's Jira token on its daemon (#2061 M5d): paste one to save it, or remove it. The token
// goes one way: the field is cleared once saved, and the daemon answers only whether one is stored.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import type { DaemonId, Project } from "@micold/protocol";
import { AppButton, AppText, AppTextField, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRead } from "../../platform/api/useRead";
import { useRequest } from "../../platform/api/useRequest";

export function JiraTokens({ daemon, projects }: { daemon: DaemonId; projects: Project[] }) {
  const t = useT();
  return (
    <View style={{ gap: spacing.sm }}>
      <AppText role="bodyStrong">{t("settings.jiraTokens.title")}</AppText>
      {projects.map((p) => (
        <JiraTokenRow key={p.id} daemon={daemon} project={p} />
      ))}
    </View>
  );
}

function JiraTokenRow({ daemon, project }: { daemon: DaemonId; project: Project }) {
  const t = useT();
  const { orchestrator } = useApi();
  const read = useRead(useCallback(() => orchestrator.getJiraToken(daemon, project.id), [orchestrator, daemon, project.id]));
  const { value: saved, set: setSaved } = read;
  const [token, setToken] = useState("");
  const { busy, failure, run } = useRequest();
  const store = (value: string | null) =>
    run(
      () => orchestrator.setJiraToken(daemon, project.id, value),
      (now) => {
        setSaved(now);
        setToken("");
      },
    );
  const label = t("settings.jiraTokens.field", { project: project.name });
  return (
    <View style={{ gap: spacing.xs }}>
      <ReadNote read={read} name={label} testID={`settings-jira-${project.id}`} />
      <AppTextField label={label} value={token} onChangeText={setToken} secure autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1 }}>
          <AppText role="caption" tone="muted">
            {saved === undefined ? "" : t(saved ? "settings.token.saved" : "settings.token.none")}
          </AppText>
        </View>
        <AppButton label={t("common.remove")} disabled={busy || !saved} onPress={() => store(null)} accessibilityLabel={t("settings.jiraTokens.remove", { project: project.name })} />
        <AppButton label={t("settings.save")} emphasis="tonal" disabled={busy || token.trim() === ""} onPress={() => store(token)} accessibilityLabel={t("settings.jiraTokens.save", { project: project.name })} />
      </View>
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </View>
  );
}
