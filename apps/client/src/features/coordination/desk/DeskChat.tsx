// The desk's chat (#2989 FR-007, FR-015): the coordinator's own session with its composer; when it cannot
// take a message, its state and why, and Start or Start again in place for who may.
import React from "react";
import { View } from "react-native";
import { ActivityIndicator } from "react-native-paper";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText, EmptyState } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionContent } from "../../sessions/SessionContent";
import { composerState } from "../coordinatorCauseKey";
import { StartFailure } from "./StartFailure";
import type { CoordinatorActions } from "./useCoordinatorActions";

export function DeskChat({ coordinator: c, actions: { start, failure } }: { coordinator: CoordinatorView; actions: Pick<CoordinatorActions, "start" | "failure"> }) {
  const t = useT();
  const { enabled, reason } = composerState(c.runtime);
  const session = useSnapshot((s) => (c.runtime.session ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  return (
    <View testID="coordinator-chat" role="region" accessibilityLabel={c.name} style={{ flex: 1, minHeight: 0, gap: spacing.sm, paddingHorizontal: spacing.md, paddingVertical: spacing.sm }}>
      {enabled && c.runtime.attempts > 0 ? (
        <AppText role="caption" tone="muted" testID="coordinator-recovered">
          {t("coordinator.page.recovered")}
        </AppText>
      ) : null}
      {enabled && session ? <SessionContent sessionId={session.id} /> : null}
      {reason ? (
        <View style={{ flex: 1, justifyContent: "center" }}>
          <EmptyState
            testID="coordinator-composer-disabled"
            title={t("coordinator.page.state", { state: t(reason.state) })}
            text={t(reason.id, { state: t(reason.state), ...(reason.cause ? { cause: t(reason.cause) } : {}) })}
            action={start ? { label: start.label, icon: start.icon, disabled: start.disabled, testID: "desk-start", onPress: start.onPress } : undefined}
          >
            {c.runtime.state === "starting" || c.runtime.state === "recovering" ? <ActivityIndicator testID="desk-progress" accessibilityLabel={t(reason.state)} /> : null}
            <StartFailure failure={failure} />
          </EmptyState>
        </View>
      ) : null}
    </View>
  );
}
