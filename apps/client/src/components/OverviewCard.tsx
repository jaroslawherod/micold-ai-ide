// One Overview card per worktree (FR-012; 2174 FR-001): its project, name, branch and every session's
// state. The card opens the worktree's Changes; each session line opens its session. The card's
// button lies behind its content rather than around it, so no button nests inside another. Each
// line is one line high, so a state change never resizes the card or moves its neighbours.
import React from "react";
import { Pressable, StyleSheet, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import type { LocationRowModel, SessionRowModel } from "../features/sidebar/store";
import { sessionLabel } from "../features/session/label";
import { useT } from "../i18n/IntlProvider";
import { useFocusRing } from "../platform/focusRing";
import type { AppTheme } from "../theme/buildTheme";
import { spacing } from "../theme/tokens.generated";
import { stateLabel, StateIndicator } from "./StateIndicator";
import { locationTitle } from "../features/sidebar/worktreeLabel";

/** A session line's fixed height: a line never grows when its state text changes. */
const LINE_HEIGHT = 32;

export interface OverviewCardProps {
  row: LocationRowModel;
  stale: boolean;
  width: number;
  /** The lines in display order (most urgent first); the row's own order without it. */
  sessions?: SessionRowModel[];
  onOpenSession?: (id: SessionId) => void;
  onOpenChanges?: (row: LocationRowModel) => void;
}

export function OverviewCard({ row, stale, width, sessions = row.sessions, onOpenSession, onOpenChanges }: OverviewCardProps) {
  const t = useT();
  const theme = useTheme() as AppTheme;
  const ring = useFocusRing(theme.colors.primary);
  const { location, project } = row;
  return (
    <View
      testID="overview-card"
      role="group"
      accessibilityLabel={t("overview.card", { project: project.name, name: locationTitle(location, t), sessions: row.sessions.length })}
      style={{ width, borderRadius: 12, backgroundColor: theme.extraColors.surfaceContainerHighest, opacity: stale ? 0.6 : 1 }}
    >
      <Pressable
        testID="overview-card-open"
        accessibilityRole="button"
        accessibilityLabel={t("overview.openChanges", { project: project.name, name: locationTitle(location, t) })}
        focusable
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        onPress={() => onOpenChanges?.(row)}
        style={[StyleSheet.absoluteFill, { borderRadius: 12 }, ring.style]}
      />
      <View pointerEvents="box-none" style={{ padding: spacing.md, gap: spacing.xs }}>
        <View pointerEvents="none">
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
  return (
    <Pressable
      testID="overview-session"
      accessibilityRole="button"
      accessibilityLabel={t("overview.openSession", { name, state: t(stateLabel(session.state)) })}
      focusable
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={() => onOpen?.(session.id)}
      style={({ pressed }) => [
        { height: LINE_HEIGHT, flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingHorizontal: spacing.xs, borderRadius: 8 },
        pressed ? { backgroundColor: theme.colors.surfaceVariant } : null,
        ring.style,
      ]}
    >
      <StateIndicator state={session.state} />
      <Text variant="bodySmall" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
        {name}
      </Text>
    </Pressable>
  );
}
