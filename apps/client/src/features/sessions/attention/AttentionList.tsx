// The attention list at the top of the sidebar (#2061 T058): each session that needs the user, as a
// button that opens it, and the offer to allow notifications while the browser has not been asked.
// A session that newly needs the user and is not in view is notified when the user allowed it.
import React from "react";
import { Pressable, View } from "react-native";
import { Text } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { StateIndicator } from "../../../ui/StateIndicator";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { sessionLabel } from "../label";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { triage } from "../../platform/overview/triage";
import { AllowNotifications } from "./AllowNotifications";
import { useAttentionNotifications } from "./useAttentionNotifications";

export interface AttentionListProps {
  /** The session open in the content pane: it is in view. */
  open?: SessionId;
  onOpenSession?: (id: SessionId) => void;
}

export function AttentionList({ open, onOpenSession }: AttentionListProps) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  useAttentionNotifications(open, onOpenSession);
  // The same set as the status bar's "Need you: N" and the Overview's group (FR-002).
  const listed = snapshot ? triage(snapshot, connection, open).needsYou : [];
  if (listed.length === 0) return null;
  return (
    <View testID="attention-list" style={{ gap: spacing.xs }}>
      <Text variant="titleSmall" accessibilityRole="header">
        {t("attention.label")}
      </Text>
      {/* Only the rows are list items: a list holds nothing else (axe aria-required-children). */}
      <View accessibilityLabel={t("attention.label")} role="list" style={{ gap: spacing.xs }}>
        {listed.map((s) => {
          const name = sessionLabel(s, t);
          return (
            <Pressable
              key={s.id}
              testID="attention-row"
              role="listitem"
              accessibilityRole="button"
              accessibilityLabel={t("attention.row", { name })}
              onPress={() => onOpenSession?.(s.id)}
              style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingVertical: spacing.xs }}
            >
              <StateIndicator state={s.state} />
              <Text variant="bodySmall" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
                {name}
              </Text>
            </Pressable>
          );
        })}
      </View>
      <AllowNotifications />
    </View>
  );
}
