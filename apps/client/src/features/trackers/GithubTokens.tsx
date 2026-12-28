// A daemon's GitHub token (#2061 M5d2): the per-daemon opt-in that lets its git and `gh` use a
// stored token (a daemon in a cluster has no `gh` login), and the token field. The token goes one
// way: the field is cleared once saved, and the daemon answers only whether one is stored.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import { Switch } from "react-native-paper";
import type { DaemonId } from "@micold/protocol";
import { AppButton, AppText, AppTextField, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRead } from "../../platform/api/useRead";
import { useRequest } from "../../platform/api/useRequest";

export function GithubTokens({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const read = useRead(useCallback(() => orchestrator.getGithubTokens(daemon), [orchestrator, daemon]));
  const { value: state, set: setState } = read;
  const [token, setToken] = useState("");
  const { busy, failure, run } = useRequest();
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
      <AppText role="bodyStrong">{t("settings.githubTokens.title")}</AppText>
      <AppText role="caption" tone="muted">{t("settings.githubTokens.hint")}</AppText>
      <ReadNote read={read} name={t("settings.githubTokens.title")} testID={`settings-github-${daemon}`} />
      {state ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <View style={{ flex: 1 }}>
            <AppText>
              {t("settings.githubTokens.use")}
            </AppText>
          </View>
          <Switch
            value={state.enabled}
            disabled={busy}
            onValueChange={(on) => run(() => orchestrator.setGithubTokensEnabled(daemon, on), setState)}
            accessibilityLabel={t("settings.githubTokens.use")}
          />
        </View>
      ) : null}
      <AppTextField label={t("settings.githubTokens.field")} value={token} onChangeText={setToken} secure autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1 }}>
          <AppText role="caption" tone="muted">
            {state === undefined ? "" : t(state.saved ? "settings.token.saved" : "settings.token.none")}
          </AppText>
        </View>
        <AppButton label={t("common.remove")} disabled={busy || !state?.saved} onPress={() => store(null)} accessibilityLabel={t("settings.githubTokens.remove")} />
        <AppButton label={t("settings.save")} emphasis="tonal" disabled={busy || token.trim() === ""} onPress={() => store(token)} accessibilityLabel={t("settings.githubTokens.save")} />
      </View>
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </View>
  );
}
