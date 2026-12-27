// The sidebar tree's worktree and session rows (FR-010, FR-011, FR-019; 2174 FR-018, FR-024): the
// content inside a TreeView row, whose accessible label (`worktreeLabel`, `sessionLabelText`) holds
// the full text. A worktree's Changes is an icon button on its own row, and from two sessions running
// in parallel a count badge opens its Runs screen (#1956 FR-007); the row's buttons are out of the tab
// order (TreeView: Shift+F10 reaches them).
import React from "react";
import { View } from "react-native";
import { LevelBadge } from "./LevelBadge";
import { AppText } from "../../../ui/AppText";
import type { ChildRow, LocationReviewRow, LocationStatus } from "@micold/protocol";
import type {
  LocationRowModel,
  SessionRowModel,
} from "./store";
import { useT } from "../../../i18n/IntlProvider";
import type { Translator } from "../../../i18n/translator";
import { locationTitle } from "../../workspaces/worktreeLabel";
import { marked, shownState } from "../../sessions/attention/attention";
import { sessionLabel } from "../../sessions/label";
import { spacing } from "../../../theme/tokens.generated";
import { SetupTag } from "../../workspaces/setup/SetupTag";
import { IconAction } from "../../../ui/IconAction";
import { ReviewBadges } from "../../review/ReviewBadges";
import { RunCountBadge } from "../../coordination/runs/RunCountBadge";
import { StateIndicator } from "../../../ui/StateIndicator";

/** A worktree that is not clean shows a glyph and a word for it (#2061 M4b, FR-021). */
const STATUS_GLYPH: Record<LocationStatus, string> = {
  missing: "⚠",
  locked: "⊘",
  prunable: "⌫",
};

/** A worktree row's accessible label: name, branch, state on disk, and "last known" when stale. */
export function worktreeLabel(
  row: LocationRowModel,
  stale: boolean,
  t: Translator["t"],
): string {
  const { location } = row;
  const status = location.status
    ? t(`worktree.status.${location.status}`)
    : undefined;
  const values = { name: locationTitle(location, t), branch: location.branch, status };
  return t(
    status
      ? stale
        ? "sidebar.locationStaleStatus"
        : "sidebar.locationStatus"
      : stale
        ? "sidebar.locationStale"
        : "sidebar.location",
    values,
  );
}

/** A session row's accessible label: its name and state, and "unreachable" while its daemon is away. */
export function sessionRowLabel(
  row: SessionRowModel,
  t: Translator["t"],
  worker?: ChildRow,
): string {
  const { session } = row;
  const values = {
    name: sessionLabel(session, t),
    state: t(`state.${shownState(session, worker)}`),
  };
  const label = t(
    session.reachable === false
      ? "sidebar.sessionUnreachable"
      : "sidebar.session",
    values,
  );
  // What the row shows as text besides its name, so a screen reader hears it too (#2383).
  const extra = [
    ...(session.waitingForMemory ? [t("session.waitingForMemory")] : []),
    ...(session.lostToOom ? [t("session.lostToOom")] : []),
  ];
  return [label, ...extra].join(", ");
}

export function SessionRowContent({
  row,
  worker,
  onDismissLostToOom,
}: {
  row: SessionRowModel;
  /** Its coordinator's row, when the session is a worker (3075). */
  worker?: ChildRow;
  /** Clears the "lost to OOM" marker (#2383 FR-011); the dismiss action is absent without it. */
  onDismissLostToOom?: (row: SessionRowModel) => void;
}) {
  const t = useT();
  const { session } = row;
  return (
    <View
      style={{
        flex: 1,
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: spacing.sm,
        paddingVertical: spacing.xs,
      }}
    >
      <StateIndicator state={shownState(session, worker)} />
      <View style={{ flex: 1, minWidth: 0 }}>
        <AppText testID="session-name" role="caption" numberOfLines={1}>
          {sessionLabel(session, t)}
        </AppText>
      </View>
      {marked(session, worker) ? (
        <View style={{ flexShrink: 0 }}>
          <AppText testID="session-attention" role="caption" tone="danger">
            {t("attention.flag")}
          </AppText>
        </View>
      ) : null}
      {session.waitingForMemory ? (
        <View style={{ flexShrink: 0 }}>
          <AppText testID="session-waiting-memory" role="caption" tone="muted">
            {t("session.waitingForMemory")}
          </AppText>
        </View>
      ) : null}
      {session.lostToOom ? (
        <>
          <View style={{ flexShrink: 0 }}>
            <AppText testID="session-lost-to-oom" role="caption" tone="danger">
              {t("session.lostToOom")}
            </AppText>
          </View>
          {onDismissLostToOom ? (
            <IconAction
              icon="close"
              label={t("session.lostToOom.dismiss", { name: sessionLabel(session, t) })}
              onPress={() => onDismissLostToOom(row)}
              tabbable={false}
              compact
              testID="session-lost-to-oom-dismiss"
            />
          ) : null}
        </>
      ) : null}
      {session.reachable === false ? (
        <View style={{ flexShrink: 0 }}>
          <AppText testID="session-unreachable" role="caption" tone="danger">
            {t("session.unreachable")}
          </AppText>
        </View>
      ) : null}
      <View style={{ flexShrink: 0 }}>
        <AppText role="caption" tone="muted">
          {t(session.kind === "terminal" ? "kind.terminal" : "kind.structured")}
        </AppText>
      </View>
    </View>
  );
}

export interface WorktreeRowContentProps {
  row: LocationRowModel;
  stale: boolean;
  /** Its pull request and issue status, when read (#2061 M4c2). */
  review?: LocationReviewRow;
  /** Opens the New session dialog on this worktree (#2310); the action is absent without it. It comes first, so Shift+F10 reaches it. */
  onNewSession?: (row: LocationRowModel) => void;
  /** Opens the location's Changes view (#2098); the badge is absent without it. */
  onOpenChanges?: (row: LocationRowModel) => void;
  /** Follows the location's setup runs for its tag (#2061 M6a2b); no tag without it. */
  onOpenSetup?: (row: LocationRowModel) => void;
  /** Sessions running in parallel now; the badge shows from two. */
  runCount?: number;
  /** Opens the location's Runs screen (#1956); the count badge is absent without it. */
  onOpenRuns?: (row: LocationRowModel) => void;
}

export function WorktreeRowContent({
  row,
  stale,
  review,
  onNewSession,
  onOpenChanges,
  onOpenSetup,
  runCount = 0,
  onOpenRuns,
}: WorktreeRowContentProps) {
  const t = useT();
  const { location } = row;
  return (
    <View style={{ flex: 1, minWidth: 0 }}>
      <View
        style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}
      >
        <LevelBadge level="worktree" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText testID="location-name" role="code" numberOfLines={1} ellipsizeMode="tail">
            {locationTitle(location, t)}
          </AppText>
        </View>
        {location.status ? (
          <View style={{ flexShrink: 0 }}>
            <AppText testID="location-status" role="caption" tone="danger">
              {STATUS_GLYPH[location.status]}{" "}
              {t(`worktree.status.${location.status}`)}
            </AppText>
          </View>
        ) : null}
        {onNewSession && !stale ? (
          <IconAction
            icon="plus"
            label={t("session.new.rowAction", { name: locationTitle(location, t) })}
            onPress={() => onNewSession(row)}
            tabbable={false}
            testID="location-new-session"
            compact
          />
        ) : null}
        {onOpenChanges && !stale ? (
          <IconAction
            icon="file-compare"
            label={t("changes.actionLabel", { name: locationTitle(location, t) })}
            onPress={() => onOpenChanges(row)}
            tabbable={false}
            testID="location-changes"
            compact
          />
        ) : null}
        {onOpenRuns && !stale ? (
          <RunCountBadge
            count={runCount}
            onPress={() => onOpenRuns(row)}
            tabbable={false}
            testID="location-runs"
          />
        ) : null}
      </View>
      {onOpenSetup && !stale ? (
        <SetupTag row={row} />
      ) : null}
      {review ? <ReviewBadges review={review} /> : null}
    </View>
  );
}
