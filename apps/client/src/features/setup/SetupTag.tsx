// A worktree row's setup tag in the sidebar (#2061 M6a2b T217, T218): "Setting up…" while its setup
// runs and "Setup failed" after a failed run, as the desktop's row tag; a run that fails while the page
// follows it raises one browser notification, which opens the project's Setup dialog.
import React, { useEffect, useRef } from "react";
import { Text, useTheme } from "react-native-paper";
import type { LocationRowModel } from "../sidebar/store";
import { useT } from "../../i18n/IntlProvider";
import { showNotification } from "../../platform/notify";
import { spacing } from "../../theme/tokens.generated";
import { locationTitle } from "../sidebar/worktreeLabel";
import { newFailure, type SeenFailures } from "./run";
import { useSetupRun } from "./useSetupRun";

export function SetupTag({ row, onOpen }: { row: LocationRowModel; onOpen: (row: LocationRowModel) => void }) {
  const t = useT();
  const theme = useTheme();
  const { project, location } = row;
  const view = useSetupRun({ daemon: project.daemonId, project: project.id, location: location.id });
  const seen = useRef<SeenFailures>(null);
  const latest = useRef({ row, onOpen });
  latest.current = { row, onOpen };
  useEffect(() => {
    const next = newFailure(seen.current, view);
    seen.current = next.seen;
    if (!next.failed) return;
    const values = { location: locationTitle(location, t), project: project.name };
    showNotification(t("setup.notifyTitle"), t("setup.notifyBody", values), () => latest.current.onOpen(latest.current.row));
  }, [view, t, location.name, project.name]);
  const state = view.run?.state;
  if (state !== "running" && state !== "failed") return null;
  const failed = state === "failed";
  return (
    <Text
      testID="location-setup"
      variant="labelSmall"
      accessibilityRole={failed ? "alert" : "text"}
      style={{ color: failed ? theme.colors.error : theme.colors.onSurfaceVariant, paddingStart: spacing.sm }}
    >
      {t(failed ? "setup.state.failed" : "setup.state.running")}
    </Text>
  );
}
