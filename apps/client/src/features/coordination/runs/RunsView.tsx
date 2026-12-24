// A worktree's Runs screen (#1956): its sessions the daemon tracks now, in "Running in parallel" and
// "Not running", each row opening its session. It reads the snapshot and keeps no copy of sessions, so
// a state change moves a row between groups at once (FR-004). The scope note is always shown (FR-008).
import React from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { Location, Project, SessionId } from "@micold/protocol";
import { BACK_ICON, IconAction } from "../../../ui/IconAction";
import { RunRow } from "./RunRow";
import { useChangingState } from "../../../platform/api/useMayChange";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { NewSessionDialog } from "../../sessions/NewSessionDialog";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { locationTitle } from "../../workspaces/worktreeLabel";
import { worktreeRuns, type Run } from "./runs";

export interface RunsViewProps {
  project: Project;
  location: Location;
  onBack: () => void;
  onOpenSession: (id: SessionId) => void;
}

function Group({ id, label, empty, runs, onOpen }: { id: string; label: string; empty: string; runs: Run[]; onOpen: (id: SessionId) => void }) {
  const t = useT();
  return (
    <View testID={`runs-group-${id}`} role="group" accessibilityLabel={t("runs.group.count", { label, count: runs.length })} style={{ gap: spacing.xs }}>
      <Text testID={`runs-group-${id}-title`} variant="titleSmall" accessibilityRole="header">
        {t("runs.group.count", { label, count: runs.length })}
      </Text>
      {runs.length === 0 ? (
        <Text testID={`runs-group-${id}-empty`} variant="bodySmall">
          {empty}
        </Text>
      ) : (
        runs.map((r) => <RunRow key={r.session.id} run={r} onOpen={onOpen} />)
      )}
    </View>
  );
}

export function RunsView({ project, location, onBack, onOpenSession }: RunsViewProps) {
  const t = useT();
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [creating, setCreating] = useChangingState(false);
  const runs = snapshot ? worktreeRuns(snapshot, location.id) : { running: [], notRunning: [], parallelCount: 0 };
  const none = runs.running.length + runs.notRunning.length === 0;
  const name = locationTitle(location, t);
  return (
    <View testID="runs-view" role="region" accessibilityLabel={t("runs.title", { project: project.name, name })} style={{ gap: spacing.md, minWidth: 0 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <IconAction icon={BACK_ICON} mirrored label={t("runs.back")} onPress={onBack} testID="runs-back" />
        <Text testID="runs-title" variant="titleMedium" accessibilityRole="header" numberOfLines={2} style={{ flex: 1, minWidth: 0 }}>
          {t("runs.title", { project: project.name, name })}
        </Text>
      </View>
      <Text testID="runs-scope" variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
        {t("runs.scope")}
      </Text>
      {none ? (
        <View testID="runs-empty" style={{ gap: spacing.sm, alignItems: "flex-start" }}>
          <Text variant="bodyMedium">{t("runs.empty")}</Text>
          <WhenMayChange>
            <Button testID="runs-new-session" mode="contained-tonal" icon="plus" onPress={() => setCreating(true)}>
              {t("runs.newSession")}
            </Button>
          </WhenMayChange>
        </View>
      ) : (
        <>
          <Group id="running" label={t("runs.group.running")} empty={t("runs.group.empty.running")} runs={runs.running} onOpen={onOpenSession} />
          <Group id="notRunning" label={t("runs.group.notRunning")} empty={t("runs.group.empty.notRunning")} runs={runs.notRunning} onOpen={onOpenSession} />
        </>
      )}
      {creating ? <NewSessionDialog visible preferredLocationId={location.id} onDismiss={() => setCreating(false)} onCreated={onOpenSession} /> : null}
    </View>
  );
}
