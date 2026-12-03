// Each project's Jira token on its daemon (#2061 M5d): paste one to save it, or remove it. The token
// goes one way: the field is cleared once saved, and the daemon answers only whether one is stored.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { DaemonId, Project } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";

export function JiraTokens({ daemon, projects }: { daemon: DaemonId; projects: Project[] }) {
  const t = useT();
  return (
    <View style={{ gap: spacing.sm }}>
      <Text variant="titleSmall">{t("settings.jiraTokens.title")}</Text>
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
      <TextInput
        label={label}
        accessibilityLabel={label}
        value={token}
        onChangeText={setToken}
        secureTextEntry
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="labelSmall" style={{ flex: 1 }}>
          {saved === undefined ? "" : t(saved ? "settings.jiraTokens.saved" : "settings.jiraTokens.none")}
        </Text>
        <Button compact disabled={busy || token.trim() === ""} onPress={() => store(token)} accessibilityLabel={t("settings.jiraTokens.save", { project: project.name })}>
          {t("settings.save")}
        </Button>
        <Button compact disabled={busy || !saved} onPress={() => store(null)} accessibilityLabel={t("settings.jiraTokens.remove", { project: project.name })}>
          {t("settings.jiraTokens.removeAction")}
        </Button>
      </View>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID="settings-jira-load-failed">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}
