// The right drawer of the approved layout (#2381 M5.5, L1 Focus): a worktree's Changes beside the list
// or the conversation, which stays in view. It opens on demand and scrolls on its own; where the pane
// has no room for both, the same view fills the pane.
import React from "react";
import { ScrollView, View, type ScrollViewProps } from "react-native";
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

export interface ChangesPanelProps {
  project: Project;
  location: Location;
  /** The board task whose changes are reviewed (#3178). */
  task?: string;
  onClose: () => void;
  /** Set where the pane has no room for both: the view fills it, with its file levels (2174 FR-030). */
  full?: { width: number; padding: number; file: string | undefined; onFile: (path: string | undefined) => void; onScroll: ScrollViewProps["onScroll"] };
}

export function ChangesPanel({ project, location, task, onClose, full }: ChangesPanelProps) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const beside = { width: CHANGES_PANEL_WIDTH, borderStartWidth: 1, borderColor: theme.colors.outlineVariant, backgroundColor: theme.extraColors.surfaceContainerLow };
  return (
    // One role in both places: another would render another element, and lose what is typed.
    <View testID={full ? undefined : "changes-panel"} role="group" accessibilityLabel={t("changes.title", { name: locationTitle(location, t) })} style={[{ minHeight: 0 }, full ? { flex: 1, minWidth: 0 } : beside]}>
      {/* Focusable so the keyboard can scroll it whatever it shows (axe scrollable-region-focusable). */}
      <ScrollView testID="changes-scroll" focusable style={{ flex: 1 }} onScroll={full?.onScroll} scrollEventThrottle={16}>
        <View testID={full ? "overview-pane" : undefined} style={{ minWidth: 0, padding: full ? full.padding : spacing.md }}>
          <ChangesView
            project={project}
            location={location}
            {...(task ? { task } : {})}
            onClose={onClose}
            panel={!full}
            width={full ? full.width : CHANGES_PANEL_WIDTH}
            {...(full ? { onFile: full.onFile, ...(full.file !== undefined ? { file: full.file } : {}) } : {})}
          />
        </View>
      </ScrollView>
    </View>
  );
}
