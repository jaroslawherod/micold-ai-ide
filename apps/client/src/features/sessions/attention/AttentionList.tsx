// The attention list at the top of the sidebar (#2061 T058): each session that needs the user, as a
// button that opens it, and the offer to allow notifications while the browser has not been asked.
// It shows the first three until asked for the rest, so that the tree stays in view (3069 FR-208).
// A session that newly needs the user and is not in view is notified when the user allowed it.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { LIST_ROW_MIN_HEIGHT } from "../../../ui/AppListRow";
import { AppButton } from "../../../ui/AppButton";
import { AppText } from "../../../ui/AppText";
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

/** How many sessions the list shows until asked for the rest. */
const SHOWN = 3;

export function AttentionList({ open, onOpenSession }: AttentionListProps) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  useAttentionNotifications(open, onOpenSession);
  const [all, setAll] = useState(false);
  // The same set as the status bar's "Need you: N" and the Overview's group (FR-002).
  const listed = snapshot ? triage(snapshot, connection, open).needsYou : [];
  if (listed.length === 0) return null;
  return (
    <View testID="attention-list" style={{ gap: spacing.xs }}>
      <View accessible accessibilityRole="header" style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <AppText role="bodyStrong">{t("attention.label")}</AppText>
        <AppText role="caption" tone="muted" testID="attention-count">
          {t("attention.count", { count: listed.length })}
        </AppText>
      </View>
      {/* Only the rows are list items: a list holds nothing else (axe aria-required-children). */}
      <View accessibilityLabel={t("attention.label")} role="list" style={{ gap: spacing.xs }}>
        {(all ? listed : listed.slice(0, SHOWN)).map((s) => {
          const name = sessionLabel(s, t);
          return (
            <Pressable
              key={s.id}
              testID="attention-row"
              role="listitem"
              accessibilityRole="button"
              accessibilityLabel={t("attention.row", { name })}
              onPress={() => onOpenSession?.(s.id)}
              style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, minHeight: LIST_ROW_MIN_HEIGHT }}
            >
              <StateIndicator state={s.state} />
              <View style={{ flex: 1, minWidth: 0 }}>
                <AppText role="caption" numberOfLines={1}>
                  {name}
                </AppText>
              </View>
            </Pressable>
          );
        })}
      </View>
      {listed.length > SHOWN ? (
        <View style={{ alignSelf: "flex-start" }}>
          <AppButton compact testID="attention-more" label={all ? t("attention.fewer") : t("attention.more", { count: listed.length - SHOWN })} expanded={all} onPress={() => setAll(!all)} />
        </View>
      ) : null}
      <AllowNotifications compact />
    </View>
  );
}
