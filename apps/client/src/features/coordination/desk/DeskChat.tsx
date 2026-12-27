// The desk's chat (#2989 FR-007, FR-015): the coordinator's own session with its composer; when it cannot
// take a message, its state and why, and Start or Start again in place for who may: a failure in a banner
// where the chat begins (R-STATE-3), any other state in the middle.
import React, { useState } from "react";
import { View } from "react-native";
import { ActivityIndicator } from "react-native-paper";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { DESK_CHAT_HEIGHT } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppText, EmptyState } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionContent } from "../../sessions/SessionContent";
import { composerState } from "../coordinatorCauseKey";
import { StartFailure } from "./StartFailure";
import type { CoordinatorActions } from "./useCoordinatorActions";

export function DeskChat({ coordinator: c, tight, actions: { start, failure } }: { coordinator: CoordinatorView; /** Under a waiting item and the workers' row: it keeps the height that shows its composer (Desk.tsx). */ tight: boolean; actions: Pick<CoordinatorActions, "start" | "failure"> }) {
  const t = useT();
  // A turn in progress and waiting messages take their height from the waiting item above (#3001).
  const [wants, setWants] = useState(0);
  // Whether the session holds no conversation yet: one that went on over a restart is the earlier one (#3064).
  const [fresh, setFresh] = useState(false);
  const { enabled, reason } = composerState(c.runtime);
  const session = useSnapshot((s) => (c.runtime.session ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  const why = reason ? t(reason.id, { state: t(reason.state), ...(reason.cause ? { cause: t(reason.cause) } : {}) }) : "";
  const action = start ? { label: start.label, icon: start.icon, disabled: start.disabled, testID: "desk-start", onPress: start.onPress } : undefined;
  return (
    <>
      {enabled && fresh && c.runtime.attempts > 0 ? (
        <View style={{ paddingHorizontal: spacing.md, paddingTop: spacing.sm }}>
          <AppText role="caption" tone="muted" testID="coordinator-recovered">
            {t("coordinator.page.recovered")}
          </AppText>
        </View>
      ) : null}
      <View testID="coordinator-chat" role="region" accessibilityLabel={c.name} style={{ flexGrow: 1, flexShrink: 1, flexBasis: tight ? DESK_CHAT_HEIGHT + wants : 0, minHeight: 0, gap: spacing.sm, paddingHorizontal: spacing.md, paddingVertical: spacing.sm }}>
        {enabled && session ? <SessionContent sessionId={session.id} inDesk tight={tight} onWantsHeight={setWants} onFresh={setFresh} /> : null}
        {reason && c.runtime.state === "failed" ? (
          <View testID="coordinator-composer-disabled" style={{ gap: spacing.sm }}>
            <AppBanner testID="desk-failed" tone="error" text={why} action={action} />
            <StartFailure failure={failure} />
          </View>
        ) : reason ? (
          <View style={{ flex: 1, justifyContent: "center" }}>
            <EmptyState
              testID="coordinator-composer-disabled"
              icon="account-tie-outline"
              title={t("coordinator.page.state", { state: t(reason.state) })}
              text={why}
              action={action}
            >
              {c.runtime.state === "starting" || c.runtime.state === "recovering" ? <ActivityIndicator testID="desk-progress" accessibilityLabel={t(reason.state)} /> : null}
              <StartFailure failure={failure} />
            </EmptyState>
          </View>
        ) : null}
      </View>
    </>
  );
}
