// One Overview card per worktree (FR-012; 2174 FR-001): its project, name, branch and every session's
// state. The card opens the worktree's Changes; each session line opens its session. The card's
// button lies behind its content rather than around it, so no button nests inside another. Each
// line is one line high, so a state change never resizes the card or moves its neighbours. From two
// sessions running in parallel a count badge sits in the header's corner, out of the flow, and opens
// the worktree's Runs screen (#1956 FR-007).
import React from "react";
import { Pressable, StyleSheet, View, type LayoutChangeEvent, type ViewStyle } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { LocationId, SessionId } from "@micold/protocol";
import type { LocationRowModel, SessionRowModel } from "../sidebar/store";
import { sessionLabel } from "../../sessions/label";
import { useT } from "../../../i18n/IntlProvider";
import { useFocusRing } from "../../../platform/focusRing";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing } from "../../../theme/tokens.generated";
import { RunCountBadge } from "../../coordination/runs/RunCountBadge";
import { stateLabel, StateIndicator } from "../../../ui/StateIndicator";
import { shownState } from "../../sessions/attention/attention";
import { useWorkerRow } from "../../sessions/attention/useWorkerRow";
import { locationTitle } from "../../workspaces/worktreeLabel";
import { PARALLEL_MIN } from "../../coordination/runs/runs";

/** A session line's fixed height: a line never grows when its state text changes. */
const LINE_HEIGHT = 32;

/** Room kept at the header's end for the count badge, so a long name ends before it. */
const BADGE_RESERVE = 40;

/** A card's height before it is measured: its heading of three lines and its session lines. */
export const estimatedCardHeight = (sessions: number): number => 96 + sessions * (LINE_HEIGHT + spacing.xs);

export interface OverviewCardProps {
  row: LocationRowModel;
  stale: boolean;
  width: number;
  /** Where the card stands, once the grid is packed (3069 FR-206). */
  place?: ViewStyle;
  /** The card's own height, for the packing. */
  onLayout?(e: LayoutChangeEvent): void;
  /** The lines in display order (most urgent first); the row's own order without it. */
  sessions?: SessionRowModel[];
  onOpenSession?: (id: SessionId) => void;
  onOpenChanges?: (row: LocationRowModel) => void;
  /** Sessions running in parallel now; the badge shows from two. */
  runCount?: number;
  /** Opens the worktree's Runs screen; no badge without it. */
  onOpenRuns?: (id: LocationId) => void;
}

export function OverviewCard({ row, stale, width, place, onLayout, sessions = row.sessions, onOpenSession, onOpenChanges, runCount = 0, onOpenRuns }: OverviewCardProps) {
  const t = useT();
  const theme = useTheme() as AppTheme;
  const ring = useFocusRing(theme.colors.primary);
  const { location, project } = row;
  return (
    <View
      testID="overview-card"
      role="group"
      accessibilityLabel={t("overview.card", { project: project.name, name: locationTitle(location, t), sessions: row.sessions.length })}
      onLayout={onLayout}
      style={[{ width, borderRadius: shape.medium, borderWidth: 1, borderColor: theme.colors.outlineVariant, backgroundColor: theme.extraColors.surfaceContainerLow, opacity: stale ? 0.6 : 1 }, place]}
    >
      <Pressable
        testID="overview-card-open"
        accessibilityRole="button"
        accessibilityLabel={t("overview.openChanges", { project: project.name, name: locationTitle(location, t) })}
        focusable
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        onPress={() => onOpenChanges?.(row)}
        style={[StyleSheet.absoluteFill, { borderRadius: shape.medium }, ring.style]}
      />
      {onOpenRuns && !stale && runCount >= PARALLEL_MIN ? (
        // A sibling above the card's button, not inside it, and before the lines so focus follows the
        // visual order; out of the flow, so the card keeps its height. A stale card's count is not live.
        <View testID="card-runs-corner" style={{ position: "absolute", top: spacing.md, end: spacing.md, zIndex: 1 }}>
          <RunCountBadge count={runCount} onPress={() => onOpenRuns(location.id)} testID="card-runs" />
        </View>
      ) : null}
      <View pointerEvents="box-none" style={{ padding: spacing.md, gap: spacing.xs }}>
        <View pointerEvents="none" style={{ paddingEnd: BADGE_RESERVE }}>
          <Text variant="labelMedium" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant }}>
            {project.name}
          </Text>
          <Text variant="titleMedium" numberOfLines={1}>
            {locationTitle(location, t)}
          </Text>
          <Text variant="bodySmall" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant }}>
            {t("overview.branch", { branch: location.branch })}
          </Text>
          {stale ? (
            <Text testID="card-stale" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
              {t("overview.stale")}
            </Text>
          ) : null}
        </View>
        {sessions.map((s) => (
          <SessionLine key={s.key} line={s} onOpen={onOpenSession} />
        ))}
      </View>
    </View>
  );
}

function SessionLine({ line, onOpen }: { line: SessionRowModel; onOpen?: (id: SessionId) => void }) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const { session } = line;
  const name = sessionLabel(session, t);
  const state = shownState(session, useWorkerRow(session.id));
  return (
    <Pressable
      testID="overview-session"
      accessibilityRole="button"
      accessibilityLabel={t("overview.openSession", { name, state: t(stateLabel(state)) })}
      focusable
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={() => onOpen?.(session.id)}
      style={({ pressed }) => [
        { height: LINE_HEIGHT, flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingHorizontal: spacing.xs, borderRadius: shape.small },
        pressed ? { backgroundColor: theme.colors.surfaceVariant } : null,
        ring.style,
      ]}
    >
      <StateIndicator state={state} />
      <Text variant="bodySmall" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
        {name}
      </Text>
    </Pressable>
  );
}
