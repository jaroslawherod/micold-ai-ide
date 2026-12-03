// A daemon's GitHub token (#2061 M5d2): the per-daemon opt-in that lets its git and `gh` use a
// stored token (a daemon in a cluster has no `gh` login), and the token field. The token goes one
// way: the field is cleared once saved, and the daemon answers only whether one is stored.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Switch, Text, TextInput } from "react-native-paper";
import type { DaemonId, GithubTokensState } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";

export function GithubTokens({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [state, setState] = useState<GithubTokensState | undefined>();
  const [token, setToken] = useState("");
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const { busy, failure, run } = useRequest();
  useEffect(() => {
    let current = true;
    setState(undefined);
    setLoadFailure(null);
    orchestrator.getGithubTokens(daemon).then(
      (s) => current && setState(s),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  const store = (value: string | null) =>
    run(
      () => orchestrator.setGithubToken(daemon, value),
      (now) => {
        setState(now);
        setToken("");
      },
    );
  return (
    <View testID={`settings-github-tokens-${daemon}`} style={{ gap: spacing.xs }}>
      <Text variant="titleSmall">{t("settings.githubTokens.title")}</Text>
      <Text variant="bodySmall">{t("settings.githubTokens.hint")}</Text>
      {state ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <Text variant="bodyMedium" style={{ flex: 1 }}>
            {t("settings.githubTokens.use")}
          </Text>
          <Switch
            value={state.enabled}
            disabled={busy}
            onValueChange={(on) => run(() => orchestrator.setGithubTokensEnabled(daemon, on), setState)}
            accessibilityLabel={t("settings.githubTokens.use")}
          />
        </View>
      ) : null}
      <TextInput
        label={t("settings.githubTokens.field")}
        accessibilityLabel={t("settings.githubTokens.field")}
        value={token}
        onChangeText={setToken}
        secureTextEntry
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="labelSmall" style={{ flex: 1 }}>
          {state === undefined ? "" : t(state.saved ? "settings.githubTokens.saved" : "settings.githubTokens.none")}
        </Text>
        <Button compact disabled={busy || token.trim() === ""} onPress={() => store(token)} accessibilityLabel={t("settings.githubTokens.save")}>
          {t("settings.save")}
        </Button>
        <Button compact disabled={busy || !state?.saved} onPress={() => store(null)} accessibilityLabel={t("settings.githubTokens.remove")}>
          {t("settings.githubTokens.removeAction")}
        </Button>
      </View>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID="settings-github-load-failed">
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
