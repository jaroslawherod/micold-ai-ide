// The attention list at the top of the sidebar (#2061 T058): each session that needs the user, as a
// button that opens it, and the offer to allow notifications while the browser has not been asked.
// A session that newly needs the user and is not in view is notified when the user allowed it.
import React, { useEffect, useRef, useState } from "react";
import { Pressable, View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { StateIndicator } from "../../../ui/StateIndicator";
import { useT } from "../../../i18n/IntlProvider";
import { notifyPermission, pageHidden, requestNotifyPermission, showNotification, type NotifyPermission } from "../../../platform/notify";
import { spacing } from "../../../theme/tokens.generated";
import { sessionLabel } from "../label";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { triage } from "../../platform/overview/triage";
import { toNotify } from "./attention";

export interface AttentionListProps {
  /** The session open in the content pane: it is in view. */
  open?: SessionId;
  onOpenSession?: (id: SessionId) => void;
}

export function AttentionList({ open, onOpenSession }: AttentionListProps) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const sessions = snapshot?.sessions;
  const [permission, setPermission] = useState<NotifyPermission>(notifyPermission);
  const flagged = useRef<Set<SessionId> | null>(null);
  const openSession = useRef(onOpenSession);
  openSession.current = onOpenSession;

  useEffect(() => {
    if (!sessions) return;
    const now = new Set(sessions.filter((s) => s.attention).map((s) => s.id));
    // The first snapshot sets the baseline: sessions flagged before this page loaded are listed, not notified.
    if (flagged.current) {
      for (const s of toNotify(flagged.current, sessions, open, pageHidden())) {
        showNotification(t("attention.notifyTitle"), t("attention.notifyBody", { name: sessionLabel(s, t) }), () => openSession.current?.(s.id));
      }
    }
    flagged.current = now;
  }, [sessions, open, t]);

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
      {permission === "default" ? (
        <Button testID="attention-allow" mode="text" compact onPress={() => void requestNotifyPermission().then(setPermission)} style={{ alignSelf: "flex-start" }}>
          {t("attention.allow")}
        </Button>
      ) : null}
    </View>
  );
}
