// Each project's Jira token on its daemon (#2061 M5d): paste one to save it, or remove it. The token
// goes one way: the field is cleared once saved, and the daemon answers only whether one is stored.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { DaemonId, Project } from "@micold/protocol";
import { AppButton, AppText, AppTextField } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { spacing } from "../../theme/tokens.generated";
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
  const [saved, setSaved] = useState<boolean | undefined>();
  const [token, setToken] = useState("");
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const { busy, failure, run } = useRequest();
  useEffect(() => {
    let current = true;
    setLoadFailure(null);
    orchestrator.getJiraToken(daemon, project.id).then(
      (s) => current && setSaved(s),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon, project.id]);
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
      {loadFailure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="settings-jira-load-failed">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </View>
  );
}
