// The right drawer of the approved layout (#2381 M5.5, L1 Focus): a worktree's Changes beside the list
// or the conversation, which stays as it was. It opens on demand and scrolls on its own; where the pane
// has no room for both, the home screen shows the Changes view in the pane instead.
import React from "react";
import { ScrollView, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { Location, Project } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import type { AppTheme } from "../../theme/buildTheme";
import { spacing } from "../../theme/tokens.generated";
import { locationTitle } from "../workspaces/worktreeLabel";
import { ChangesView } from "./ChangesView";

/** The mockup's drawer, in px. */
export const CHANGES_PANEL_WIDTH = 400;
/** The least width that leaves the conversation usable beside the drawer. */
const BESIDE_MIN = 360;

/** Whether a content pane `width` px wide takes the drawer. */
export const fitsBeside = (width: number) => width >= CHANGES_PANEL_WIDTH + BESIDE_MIN;

export function ChangesPanel({ project, location, onClose }: { project: Project; location: Location; onClose: () => void }) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  return (
    <View
      testID="changes-panel"
      role="complementary"
      accessibilityLabel={t("changes.title", { name: locationTitle(location, t) })}
      style={{ width: CHANGES_PANEL_WIDTH, minHeight: 0, borderStartWidth: 1, borderColor: theme.colors.outlineVariant, backgroundColor: theme.extraColors.surfaceContainerLow }}
    >
      {/* Focusable so the keyboard can scroll it whatever it shows (axe scrollable-region-focusable). */}
      <ScrollView testID="changes-scroll" focusable style={{ flex: 1 }} contentContainerStyle={{ padding: spacing.md }}>
        <ChangesView project={project} location={location} width={CHANGES_PANEL_WIDTH} onClose={onClose} panel />
      </ScrollView>
    </View>
  );
}
