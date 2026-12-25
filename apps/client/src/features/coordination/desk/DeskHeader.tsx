// The desk's header (#2989 FR-006): the selected coordinator's name, its state in words and its projects.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { CutText, StateMark } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { coordinatorMark, projectLabel } from "../coordinatorCauseKey";

export function DeskHeader({ coordinator: c }: { coordinator: CoordinatorView }) {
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
      </View>
      <CutText role="caption" tone="muted" testID="coordinator-projects">
        {c.projects.map((identity) => projectLabel(identity, projects)).join(", ")}
      </CutText>
    </View>
  );
}
