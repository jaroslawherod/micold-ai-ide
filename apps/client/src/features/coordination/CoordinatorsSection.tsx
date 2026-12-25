// The sidebar's "Coordinators" section (#2778 US1, FR-001, FR-003): every coordinator by name with
// its state in words, from the snapshot and its feed (FR-041), and "New coordinator" for who may
// change things, also when the list is empty. A row opens the coordinator's page.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { Badge } from "react-native-paper";
import { AppButton } from "../../ui/AppButton";
import { LIST_ROW_MIN_HEIGHT } from "../../ui/AppListRow";
import { AppText } from "../../ui/AppText";
import { useMayChange } from "../../platform/api/useMayChange";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { needsYouCounts } from "./child";
import { coordinatorStateKey } from "./coordinatorCauseKey";
import { useQuestionNotifications } from "./useQuestionNotifications";
import { NewCoordinatorDialog } from "./NewCoordinatorDialog";

/** The address of a coordinator's page. */
export const coordinatorHref = (id: string) => ({
  pathname: "/coordinator",
  params: { id },
});

/** Opens a coordinator's page. The router is loaded on use, so the sidebar renders without it (its component tests). */
export function openCoordinator(id: string): void {
  void import("expo-router").then(({ router }) =>
    router.push(coordinatorHref(id) as never),
  );
}

export function CoordinatorsSection() {
  const t = useT();
  const mayChange = useMayChange();
  const snapshot = useSnapshot((s) => s.snapshot);
  const coordinators = snapshot?.coordinators ?? [];
  const counts = needsYouCounts(snapshot);
  useQuestionNotifications();
  const [creating, setCreating] = useState(false);
  return (
    <View
      testID="sidebar-coordinators"
      role="region"
      accessibilityLabel={t("coordinator.section.title")}
      style={{ gap: spacing.xs }}
    >
      <View accessible role="heading" aria-level={2}>
        <AppText role="bodyStrong">{t("coordinator.section.title")}</AppText>
      </View>
      {coordinators.length === 0 ? (
        <AppText role="caption" tone="muted">{t("coordinator.empty")}</AppText>
      ) : null}
      {coordinators.map((c) => (
        <Pressable
          key={c.id}
          testID={`coordinator-row-${c.name}`}
          accessibilityRole="link"
          accessibilityLabel={t("coordinator.open", { name: c.name })}
          onPress={() => openCoordinator(c.id)}
          style={{
            flexDirection: "row",
            justifyContent: "space-between",
            alignItems: "center",
            gap: spacing.sm,
            minHeight: LIST_ROW_MIN_HEIGHT,
          }}
        >
          <AppText>{c.name}</AppText>
          <AppText role="caption" tone="muted" testID={`coordinator-row-state-${c.name}`}>
            {t(coordinatorStateKey(c.runtime.state))}
          </AppText>
          {counts.get(c.id) ? (
            <Badge
              testID={`coordinator-row-badge-${c.name}`}
              accessibilityLabel={t("needsYou.badge", {
                count: counts.get(c.id),
              })}
            >
              {counts.get(c.id)}
            </Badge>
          ) : null}
        </Pressable>
      ))}
      {mayChange ? (
        <View style={{ alignSelf: "flex-start" }}>
          <AppButton
            compact
            icon="account-tie-outline"
            testID="new-coordinator-action"
            label={t("coordinator.new.action")}
            onPress={() => setCreating(true)}
          />
        </View>
      ) : null}
      {creating ? (
        <NewCoordinatorDialog
          onDismiss={() => setCreating(false)}
          onDone={(row) => {
            setCreating(false);
            openCoordinator(row.id);
          }}
        />
      ) : null}
    </View>
  );
}
