// A daemon's GitHub tokens (#2126 M6, FR-013, FR-017): a daemon that takes the orchestrator's tokens
// shows what it holds now, by name, project and task, never a value, in place of its own token
// block; a daemon too old to report them (`unsupported`) keeps the block and says per-project tokens
// need a newer daemon. Only a refusal says that: a read that did not get through shows why (#3109).
import React, { useCallback } from "react";
import { View } from "react-native";
import { ApiError, type DaemonId, type HeldTokenEntry } from "@micold/protocol";
import { AppText, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { useRead } from "../../platform/api/useRead";
import { spacing } from "../../theme/tokens.generated";
import { GithubTokens } from "./GithubTokens";

/** What the daemon answered: its holdings, or that it keeps its own token. */
type Held = { kind: "held"; tokens: HeldTokenEntry[] } | { kind: "own"; older: boolean };

export function DaemonGithubTokens({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const read = useRead(
    useCallback(
      () =>
        orchestrator.getHeldTokens(daemon).then(
          (tokens): Held => ({ kind: "held", tokens }),
          (err: unknown): Held => {
            if (err instanceof ApiError && err.code === "refused") return { kind: "own", older: err.reason === "unsupported" };
            throw err;
          },
        ),
      [orchestrator, daemon],
    ),
  );
  const held = read.value;
  if (held === undefined) return <ReadNote read={read} name={t("settings.heldTokens.title")} testID={`settings-held-tokens-${daemon}`} />;
  if (held.kind === "own") {
    return (
      <View style={{ gap: spacing.xs }}>
        <GithubTokens daemon={daemon} />
        {held.older ? <AppText role="caption" tone="muted">{t("settings.heldTokens.needsNewer")}</AppText> : null}
      </View>
    );
  }
  return (
    <View testID={`settings-held-tokens-${daemon}`} style={{ gap: spacing.xs }}>
      <AppText role="bodyStrong">{t("settings.heldTokens.title")}</AppText>
      <AppText role="caption" tone="muted">{t("settings.heldTokens.moved")}</AppText>
      {held.tokens.length === 0 ? (
        <AppText role="caption" tone="muted">{t("settings.heldTokens.empty")}</AppText>
      ) : (
        held.tokens.map((h) => (
          <AppText key={h.task}>
            {t("settings.heldTokens.row", { name: h.name, project: h.project, task: h.task })}
          </AppText>
        ))
      )}
    </View>
  );
}
