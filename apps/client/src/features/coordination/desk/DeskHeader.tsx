// The desk's header (#2989 FR-006): the selected coordinator's name, its state in words and its projects.
import React from "react";
import { View } from "react-native";
import { SegmentedButtons, useTheme } from "react-native-paper";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText, CutText, StateMark } from "../../../ui";
import { OverflowMenu, type OverflowMenuItem } from "../../../ui/OverflowMenu";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { coordinatorMark, projectLabel } from "../coordinatorCauseKey";
import type { CoordinatorTab } from "../useCoordinatorTab";

export interface DeskHeaderProps {
  coordinator: CoordinatorView;
  tab: CoordinatorTab;
  onTab(tab: CoordinatorTab): void;
  /** The overflow menu's items; no menu without one. */
  menu: readonly OverflowMenuItem[];
  failure: string | null;
}

export function DeskHeader({ coordinator: c, tab, onTab, menu, failure }: DeskHeaderProps) {
  const t = useT();
  const { colors } = useTheme();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const mark = coordinatorMark(c.runtime.state);
  return (
    <View testID="desk-header" style={{ gap: spacing.xs, paddingHorizontal: spacing.md, paddingVertical: spacing.sm, borderBottomWidth: 1, borderColor: colors.outlineVariant }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flexShrink: 1, minWidth: 0 }}>
          <CutText role="title">{c.name}</CutText>
        </View>
        <StateMark {...mark} label={t(mark.label)} textTestID="coordinator-state" />
        <View style={{ flex: 1 }} />
        {menu.length > 0 ? <OverflowMenu label={t("desk.menu", { name: c.name })} items={menu} testID="desk-menu" /> : null}
      </View>
      <CutText role="caption" tone="muted" testID="coordinator-projects">
        {c.projects.map((identity) => projectLabel(identity, projects)).join(", ")}
      </CutText>
      {failure ? (
        <View accessibilityRole="alert">
          <AppText role="caption" tone="danger" testID="coordinator-failure">
            {failure}
          </AppText>
        </View>
      ) : null}
      <SegmentedButtons
        density="small"
        value={tab}
        onValueChange={(v) => onTab(v as CoordinatorTab)}
        buttons={[
          { value: "chat", label: t("needsYou.tabs.chat"), testID: "coordinator-tab-chat" },
          { value: "kanban", label: t("needsYou.tabs.board"), testID: "coordinator-tab-kanban" },
          { value: "children", label: t("needsYou.tabs.children"), testID: "coordinator-tab-children" },
        ]}
      />
    </View>
  );
}
