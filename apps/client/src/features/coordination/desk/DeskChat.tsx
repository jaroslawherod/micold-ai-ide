// The desk's chat (#2989 FR-007, FR-015): the coordinator's own session with its composer; when it cannot
// take a message, why not.
import React from "react";
import { View } from "react-native";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionContent } from "../../sessions/SessionContent";
import { composerState } from "../coordinatorCauseKey";

export function DeskChat({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const composer = composerState(c.runtime);
  const session = useSnapshot((s) => (c.runtime.session ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  const { reason } = composer;
  return (
    <View testID="coordinator-chat" role="region" accessibilityLabel={c.name} style={{ flex: 1, minHeight: 0, gap: spacing.sm, paddingHorizontal: spacing.md, paddingVertical: spacing.sm }}>
      {composer.enabled && c.runtime.attempts > 0 ? (
        <AppText role="caption" tone="muted" testID="coordinator-recovered">
          {t("coordinator.page.recovered")}
        </AppText>
      ) : null}
      {composer.enabled && session ? <SessionContent sessionId={session.id} /> : null}
      {reason ? (
        <AppText testID="coordinator-composer-disabled">{t(reason.id, { state: t(reason.state), ...(reason.cause ? { cause: t(reason.cause) } : {}) })}</AppText>
      ) : null}
    </View>
  );
}
