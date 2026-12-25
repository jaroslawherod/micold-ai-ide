// The sidebar tree's worktree and session rows (FR-010, FR-011, FR-019; 2174 FR-018, FR-024): the
// content inside a TreeView row, whose accessible label (`worktreeLabel`, `sessionLabelText`) holds
// the full text. A worktree's Changes is an icon button on its own row, and from two sessions running
// in parallel a count badge opens its Runs screen (#1956 FR-007); the row's buttons are out of the tab
// order (TreeView: Shift+F10 reaches them).
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { LocationReviewRow, LocationStatus } from "@micold/protocol";
import type {
  LocationRowModel,
  SessionRowModel,
} from "./store";
import { useT } from "../../../i18n/IntlProvider";
import type { Translator } from "../../../i18n/translator";
import { locationTitle } from "../../workspaces/worktreeLabel";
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
): string {
  const { session } = row;
  const values = {
    name: sessionLabel(session, t),
    state: t(`state.${session.state}`),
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
  onDismissLostToOom,
}: {
  row: SessionRowModel;
  /** Clears the "lost to OOM" marker (#2383 FR-011); the dismiss action is absent without it. */
  onDismissLostToOom?: (row: SessionRowModel) => void;
}) {
  const t = useT();
  const theme = useTheme();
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
      <StateIndicator state={session.state} />
      <Text
        testID="session-name"
        variant="bodySmall"
        numberOfLines={1}
        style={{ flex: 1, minWidth: 0 }}
      >
        {sessionLabel(session, t)}
      </Text>
      {session.attention ? (
        <Text
          testID="session-attention"
          variant="labelSmall"
          style={{ color: theme.colors.error, flexShrink: 0 }}
        >
          {t("attention.flag")}
        </Text>
      ) : null}
      {session.waitingForMemory ? (
        <Text
          testID="session-waiting-memory"
          variant="labelSmall"
          style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}
        >
          {t("session.waitingForMemory")}
        </Text>
      ) : null}
      {session.lostToOom ? (
        <>
          <Text
            testID="session-lost-to-oom"
            variant="labelSmall"
            style={{ color: theme.colors.error, flexShrink: 0 }}
          >
            {t("session.lostToOom")}
          </Text>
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
        <Text
          testID="session-unreachable"
          variant="labelSmall"
          style={{ color: theme.colors.error, flexShrink: 0 }}
        >
          {t("session.unreachable")}
        </Text>
      ) : null}
      <Text
        variant="labelSmall"
        style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}
      >
        {t(session.kind === "terminal" ? "kind.terminal" : "kind.structured")}
      </Text>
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
  const theme = useTheme();
  const { location } = row;
  return (
    <View style={{ flex: 1, minWidth: 0 }}>
      <View
        style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}
      >
        <Text
          testID="location-name"
          variant="bodyMedium"
          numberOfLines={1}
          ellipsizeMode="tail"
          style={{ flex: 1, minWidth: 0 }}
        >
          {locationTitle(location, t)}
        </Text>
        {location.status ? (
          <Text
            testID="location-status"
            variant="labelSmall"
            style={{ color: theme.colors.error, flexShrink: 0 }}
          >
            {STATUS_GLYPH[location.status]}{" "}
            {t(`worktree.status.${location.status}`)}
          </Text>
        ) : null}
        {onNewSession && !stale ? (
          <IconAction
            icon="plus"
            label={t("session.new.rowAction", { name: locationTitle(location, t) })}
            onPress={() => onNewSession(row)}
            tabbable={false}
            testID="location-new-session"
          />
        ) : null}
        {onOpenChanges && !stale ? (
          <IconAction
            icon="file-compare"
            label={t("changes.actionLabel", { name: locationTitle(location, t) })}
            onPress={() => onOpenChanges(row)}
            tabbable={false}
            testID="location-changes"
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
        <SetupTag row={row} onOpen={onOpenSetup} />
      ) : null}
      {review ? <ReviewBadges review={review} /> : null}
    </View>
  );
}
