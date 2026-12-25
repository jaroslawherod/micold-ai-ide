// The desk's header (#2989 FR-006): the selected coordinator's name, its state in words, its projects,
// and what it and its new workers run on (#2811 FR-008), which a phone shows too, but not above
// its chat while something waits: the question needs the height (#2989 SC-002).
// Where the desk has no right column it also holds the badge of what waits; a phone has neither tabs nor projects.
import React from "react";
import { Pressable, View } from "react-native";
import { Badge, SegmentedButtons, useTheme } from "react-native-paper";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText, CutText, StateMark } from "../../../ui";
import { BUTTON_HEIGHT } from "../../../ui/AppButton";
import { OverflowMenu, type OverflowMenuItem } from "../../../ui/OverflowMenu";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { effortLabel, modelLabel } from "../../sessions/transcript/sessionChoices";
import { needsYouCounts, shownChoice } from "../child";
import { coordinatorMark, projectLabel } from "../coordinatorCauseKey";
import type { CoordinatorTab } from "../useCoordinatorTab";
import { ReadOnly } from "./ReadOnly";
import { StartFailure } from "./StartFailure";

export interface DeskHeaderProps {
  coordinator: CoordinatorView;
  /** The shown tab; none on a phone, which has no tabs. */
  tab?: CoordinatorTab;
  onTab(tab: CoordinatorTab): void;
  /** Opens the "Needs you" view, where no right column shows it. */
  onOpenNeeds?(): void;
  /** What waits for the user is shown right below, in the height the header leaves: a phone's chat. */
  sharesHeight?: boolean;
  /** The overflow menu's items; no menu without one. */
  menu: readonly OverflowMenuItem[];
  failure: string | null;
}

export function DeskHeader({ coordinator: c, tab, onTab, onOpenNeeds, sharesHeight = false, menu, failure }: DeskHeaderProps) {
  const t = useT();
  const { colors } = useTheme();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const waiting = useSnapshot((s) => (onOpenNeeds ? (needsYouCounts(s.snapshot).get(c.id) ?? 0) : 0));
  const mark = coordinatorMark(c.runtime.state);
  return (
    <View testID="desk-header" style={{ gap: spacing.xs, paddingHorizontal: spacing.md, paddingVertical: spacing.sm, borderBottomWidth: 1, borderColor: colors.outlineVariant }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flexShrink: 1, minWidth: 0 }}>
          <CutText role="title">{c.name}</CutText>
        </View>
        <StateMark {...mark} label={t(mark.label)} textTestID="coordinator-state" />
        <View style={{ flex: 1 }} />
        {waiting > 0 ? (
          <Pressable testID="desk-needs-badge" accessibilityRole="button" accessibilityLabel={t("needsYou.badge", { count: waiting })} onPress={onOpenNeeds} style={{ minWidth: BUTTON_HEIGHT, minHeight: BUTTON_HEIGHT, alignItems: "center", justifyContent: "center" }}>
            <Badge style={{ alignSelf: "center" }}>{waiting}</Badge>
          </Pressable>
        ) : null}
        {menu.length > 0 ? <OverflowMenu label={t("desk.menu", { name: c.name })} items={menu} testID="desk-menu" /> : null}
      </View>
      {tab ? (
        <CutText role="caption" tone="muted" testID="coordinator-projects">
          {c.projects.map((identity) => projectLabel(identity, projects)).join(", ")}
        </CutText>
      ) : null}
      {sharesHeight && waiting > 0 ? null : <Choices coordinator={c} />}
      <ReadOnly text="coordinator.page.readOnly" />
      <StartFailure failure={failure} />
      {tab ? (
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
      ) : null}
    </View>
  );
}

/** The model and effort the coordinator runs on, and those its new workers start on. */
function Choices({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const session = useSnapshot((s) => (c.runtime.session ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  const own = shownChoice(session, c.choices);
  const workers = shownChoice(undefined, { model: c.choices?.worker_model, effort: c.choices?.worker_effort });
  return (
    <View style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.md }}>
      <AppText role="caption" tone="muted" testID="coordinator-choices">
        {t("coordinator.page.choices", { model: modelLabel(t, own.model), effort: effortLabel(t, own.effort) })}
      </AppText>
      <AppText role="caption" tone="muted" testID="coordinator-worker-choices-shown">
        {t("coordinator.page.workerChoices", { model: modelLabel(t, workers.model), effort: effortLabel(t, workers.effort) })}
      </AppText>
    </View>
  );
}
