// A daemon's GitHub tokens (#2126 M6, FR-013, FR-017): a daemon that takes the orchestrator's tokens
// shows what it holds now, by name, project and task, never a value, in place of its own token
// block; a daemon too old to report them (`unsupported`) keeps the block and says per-project tokens
// need a newer daemon.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { ApiError, type DaemonId, type HeldTokenEntry } from "@micold/protocol";
import { AppText } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { GithubTokens } from "./GithubTokens";

/** What the daemon answered: its holdings, or that it keeps its own token. */
type Held = { kind: "held"; tokens: HeldTokenEntry[] } | { kind: "own"; older: boolean };

export function DaemonGithubTokens({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [held, setHeld] = useState<Held | undefined>();
  useEffect(() => {
    let current = true;
    setHeld(undefined);
    orchestrator.getHeldTokens(daemon).then(
      (tokens) => current && setHeld({ kind: "held", tokens }),
      (err: unknown) =>
        current && setHeld({ kind: "own", older: err instanceof ApiError && err.reason === "unsupported" }),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  if (held === undefined) return null;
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
