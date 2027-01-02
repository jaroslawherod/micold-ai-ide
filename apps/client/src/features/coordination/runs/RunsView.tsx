// A worktree's Runs screen (#1956): its sessions the daemon tracks now, in "Running in parallel" and
// "Not running", each row opening its session. It reads the snapshot and keeps no copy of sessions, so
// a state change moves a row between groups at once (FR-004). The scope note is always shown (FR-008).
import React from "react";
import { View } from "react-native";
import type { Location, Project, SessionId } from "@micold/protocol";
import { AppButton } from "../../../ui/AppButton";
import { AppText } from "../../../ui/AppText";
import { EmptyState } from "../../../ui/EmptyState";
import { BACK_ICON, IconAction } from "../../../ui/IconAction";
import { RunRow } from "./RunRow";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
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
      <AppText testID={`runs-group-${id}-title`} role="bodyStrong" accessibilityRole="header">
        {t("runs.group.count", { label, count: runs.length })}
      </AppText>
      {runs.length === 0 ? (
        <AppText testID={`runs-group-${id}-empty`} role="caption" tone="muted">
          {empty}
        </AppText>
      ) : (
        runs.map((r) => <RunRow key={r.session.id} run={r} onOpen={onOpen} />)
      )}
    </View>
  );
}

export function RunsView({ project, location, onBack, onOpenSession }: RunsViewProps) {
  const t = useT();
  const mayChange = useMayChange();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [creating, setCreating] = useChangingState(false);
  const runs = snapshot ? worktreeRuns(snapshot, location.id) : { running: [], notRunning: [], parallelCount: 0 };
  const none = runs.running.length + runs.notRunning.length === 0;
  const name = locationTitle(location, t);
  return (
    <View testID="runs-view" role="region" accessibilityLabel={t("runs.title", { project: project.name, name })} style={{ gap: spacing.md, minWidth: 0 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <IconAction icon={BACK_ICON} mirrored label={t("runs.back")} onPress={onBack} testID="runs-back" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText testID="runs-title" role="heading" numberOfLines={2}>
            {t("runs.title", { project: project.name, name })}
          </AppText>
        </View>
      </View>
      <AppText testID="runs-scope" role="caption" tone="muted">
        {t("runs.scope")}
      </AppText>
      {none ? (
        <EmptyState testID="runs-empty" icon="play-circle-outline" title={t("runs.empty")} text={t(mayChange ? "runs.emptyHint" : "runs.emptyHint.viewer")}>
          <WhenMayChange>
            <AppButton testID="runs-new-session" emphasis="tonal" icon="plus" onPress={() => setCreating(true)} label={t("runs.newSession")} />
          </WhenMayChange>
        </EmptyState>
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
