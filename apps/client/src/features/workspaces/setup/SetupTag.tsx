// A worktree row's setup tag in the sidebar (#2061 M6a2b T217, T218): "Setting up…" while its setup
// runs and "Setup failed" after a failed run. The notification of a failure is SetupNotifier's.
import React from "react";
import { View } from "react-native";
import { AppText } from "../../../ui/AppText";
import type { LocationRowModel } from "../../platform/sidebar/store";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { useSetupRun } from "./useSetupRun";

export function SetupTag({ row }: { row: LocationRowModel }) {
  const t = useT();
  const { project, location } = row;
  const view = useSetupRun({ daemon: project.daemonId, project: project.id, location: location.id });
  const state = view.run?.state;
  if (state !== "running" && state !== "failed") return null;
  const failed = state === "failed";
  return (
    <View testID="location-setup" accessible accessibilityRole={failed ? "alert" : "text"} style={{ paddingStart: spacing.sm }}>
      <AppText role="caption" tone={failed ? "danger" : "muted"}>
        {t(failed ? "setup.state.failed" : "setup.state.running")}
      </AppText>
    </View>
  );
}
