// One Overview card per worktree (FR-012; 2174 FR-001): its project, name, branch and every session's
// state. The card opens the worktree's Changes; each session line opens its session. The card's
// button lies behind its content rather than around it, so no button nests inside another. Each
// line is one line high, so a state change never resizes the card or moves its neighbours. From two
// sessions running in parallel a count badge sits in the header's corner, out of the flow, and opens
// the worktree's Runs screen (#1956 FR-007).
import React from "react";
import { Pressable, StyleSheet, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { LocationId, SessionId } from "@micold/protocol";
import type { LocationRowModel, SessionRowModel } from "../sidebar/store";
import { sessionLabel } from "../../sessions/label";
import { useT } from "../../../i18n/IntlProvider";
import { useFocusRing } from "../../../platform/focusRing";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppCard } from "../../../ui/AppCard";
import { AppText } from "../../../ui/AppText";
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

export interface OverviewCardProps {
  row: LocationRowModel;
  stale: boolean;
  width: number;
  /** The lines in display order (most urgent first); the row's own order without it. */
  sessions?: SessionRowModel[];
  onOpenSession?: (id: SessionId) => void;
  onOpenChanges?: (row: LocationRowModel) => void;
  /** Sessions running in parallel now; the badge shows from two. */
  runCount?: number;
  /** Opens the worktree's Runs screen; no badge without it. */
  onOpenRuns?: (id: LocationId) => void;
}

export function OverviewCard({ row, stale, width, sessions = row.sessions, onOpenSession, onOpenChanges, runCount = 0, onOpenRuns }: OverviewCardProps) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const ring = useFocusRing(theme.colors.primary);
  const { location, project } = row;
  return (
    <View
      testID="overview-card"
      role="group"
      accessibilityLabel={t("overview.card", { project: project.name, name: locationTitle(location, t), sessions: row.sessions.length })}
      // The card's own tone under it, so the named element is the one that carries the colour.
      style={{ width, opacity: stale ? 0.6 : 1, backgroundColor: theme.extraColors.surfaceContainerLow, borderRadius: shape.medium }}
    >
      <AppCard fill gap="xs">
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
        <View pointerEvents="box-none" style={{ gap: spacing.xs }}>
          <View pointerEvents="none" style={{ paddingEnd: BADGE_RESERVE }}>
            <AppText role="caption" tone="muted" numberOfLines={1}>
              {project.name}
            </AppText>
            <AppText role="heading" accessibilityRole="text" numberOfLines={1}>
              {locationTitle(location, t)}
            </AppText>
            <AppText role="caption" tone="muted" numberOfLines={1}>
              {t("overview.branch", { branch: location.branch })}
            </AppText>
            {stale ? (
              <AppText testID="card-stale" role="caption" tone="muted">
                {t("overview.stale")}
              </AppText>
            ) : null}
          </View>
          {sessions.map((s) => (
            <SessionLine key={s.key} line={s} onOpen={onOpenSession} />
          ))}
        </View>
      </AppCard>
    </View>
  );
}

function SessionLine({ line, onOpen }: { line: SessionRowModel; onOpen?: (id: SessionId) => void }) {
  const t = useT();
  const theme = useTheme<AppTheme>();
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
        pressed ? { backgroundColor: theme.extraColors.surfaceContainer } : null,
        ring.style,
      ]}
    >
      <StateIndicator state={state} />
      <View style={{ flex: 1, minWidth: 0 }}>
        <AppText numberOfLines={1}>
          {name}
        </AppText>
      </View>
    </Pressable>
  );
}
