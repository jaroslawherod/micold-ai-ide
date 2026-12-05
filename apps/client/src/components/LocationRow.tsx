// A worktree row with its sessions (FR-010, FR-011, FR-019): one line per name, the full text in
// the accessible label, the state indicator first so a long name never moves it.
import React from "react";
import { Pressable, View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { LocationReviewRow, LocationStatus, RowKey, SessionId } from "@micold/protocol";
import type { LocationRowModel, SessionRowModel } from "../features/sidebar/store";
import { useT } from "../i18n/IntlProvider";
import { sessionLabel } from "../features/session/label";
import { useFocusRing } from "../platform/focusRing";
import { spacing } from "../theme/tokens.generated";
import { SetupTag } from "../features/setup/SetupTag";
import { ReviewBadges } from "./ReviewBadges";
import { StateIndicator } from "./StateIndicator";

/** A worktree that is not clean shows a glyph and a word for it (#2061 M4b, FR-021). */
const STATUS_GLYPH: Record<LocationStatus, string> = { missing: "⚠", locked: "⊘", prunable: "⌫" };

function SessionRow({ row, onOpen, open }: { row: SessionRowModel; onOpen?: (id: SessionId) => void; open: boolean }) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const { session } = row;
  const unreachable = session.reachable === false;
  const name = sessionLabel(session, t);
  const values = { name, state: t(`state.${session.state}`) };
  const content = (
    <>
      <StateIndicator state={session.state} />
      <Text variant="bodySmall" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
        {name}
      </Text>
      {session.attention ? (
        <Text testID="session-attention" variant="labelSmall" style={{ color: theme.colors.error, flexShrink: 0 }}>
          {t("attention.flag")}
        </Text>
      ) : null}
      {unreachable ? (
        <Text testID="session-unreachable" variant="labelSmall" style={{ color: theme.colors.error, flexShrink: 0 }}>
          {t("session.unreachable")}
        </Text>
      ) : null}
      <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
        {t(session.kind === "terminal" ? "kind.terminal" : "kind.structured")}
      </Text>
    </>
  );
  const rowStyle = { flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingStart: spacing.lg } as const;
  const label = t(unreachable ? "sidebar.sessionUnreachable" : "sidebar.session", values);
  if (!onOpen) {
    return (
      <View testID="session-row" accessible accessibilityLabel={label} style={rowStyle}>
        {content}
      </View>
    );
  }
  return (
    <Pressable
      testID="session-row"
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ selected: open }}
      focusable
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={() => onOpen(session.id)}
      style={[rowStyle, { paddingVertical: spacing.xs, borderRadius: 8 }, open ? { backgroundColor: theme.colors.secondaryContainer } : null, ring.style]}
    >
      {content}
    </Pressable>
  );
}

export interface LocationRowProps {
  row: LocationRowModel;
  stale: boolean;
  selected: boolean;
  onSelect: (key: RowKey) => void;
  /** Makes a session row a button that opens its content (FR-014b). */
  onOpenSession?: (id: SessionId) => void;
  /** The session open in the content pane: its row is marked selected (#2061 T089). */
  openSession?: SessionId;
  /** Its pull request and issue status, when read (#2061 M4c2). */
  review?: LocationReviewRow;
  /** Opens the location's Changes view (#2098); the action is absent without it. */
  onOpenChanges?: (row: LocationRowModel) => void;
  /** Follows the location's setup runs for its tag, and opens the project's Setup from its failure notification (#2061 M6a2b); no tag without it. */
  onOpenSetup?: (row: LocationRowModel) => void;
}

function LocationRowView({ row, stale, selected, onSelect, onOpenSession, openSession, review, onOpenChanges, onOpenSetup }: LocationRowProps) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const { location } = row;
  const status = location.status ? t(`worktree.status.${location.status}`) : undefined;
  const values = { name: location.name, branch: location.branch, status };
  const label = t(status ? (stale ? "sidebar.locationStaleStatus" : "sidebar.locationStatus") : stale ? "sidebar.locationStale" : "sidebar.location", values);
  return (
    <View style={{ opacity: stale ? 0.6 : 1 }}>
      <Pressable
        testID="location-row"
        accessibilityRole="button"
        accessibilityLabel={label}
        accessibilityState={{ selected }}
        focusable
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        onPress={() => onSelect(row.key)}
        style={[
          { paddingVertical: spacing.xs, paddingHorizontal: spacing.sm, borderRadius: 8 },
          selected ? { backgroundColor: theme.colors.secondaryContainer } : null,
          ring.style,
          { flexDirection: "row", alignItems: "center", gap: spacing.sm },
        ]}
      >
        <Text testID="location-name" variant="bodyMedium" numberOfLines={1} ellipsizeMode="tail" style={{ flex: 1, minWidth: 0 }}>
          {location.name}
        </Text>
        {location.status ? (
          <Text testID="location-status" variant="labelSmall" style={{ color: theme.colors.error, flexShrink: 0 }}>
            {STATUS_GLYPH[location.status]} {status}
          </Text>
        ) : null}
      </Pressable>
      {onOpenChanges && !stale ? (
        <Button compact testID="location-changes" mode="text" onPress={() => onOpenChanges(row)} accessibilityLabel={t("changes.actionLabel", { name: location.name })} style={{ alignSelf: "flex-start" }}>
          {t("changes.action")}
        </Button>
      ) : null}
      {onOpenSetup && !stale ? <SetupTag row={row} onOpen={onOpenSetup} /> : null}
      {review ? <ReviewBadges review={review} /> : null}
      {row.sessions.length === 0 ? (
        <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant, paddingStart: spacing.lg }}>
          {t("sidebar.noSessions")}
        </Text>
      ) : (
        row.sessions.map((s) => <SessionRow key={s.key} row={s} onOpen={onOpenSession} open={s.session.id === openSession} />)
      )}
    </View>
  );
}

/** Rows whose entities are unchanged skip rendering: `applyChanges` keeps their references (SC-002). */
export function sameRow(a: LocationRowProps, b: LocationRowProps): boolean {
  return (
    a.stale === b.stale &&
    a.selected === b.selected &&
    a.onSelect === b.onSelect &&
    a.onOpenSession === b.onOpenSession &&
    a.openSession === b.openSession &&
    a.review === b.review &&
    a.onOpenChanges === b.onOpenChanges &&
    a.onOpenSetup === b.onOpenSetup &&
    a.row.location === b.row.location &&
    a.row.project === b.row.project &&
    a.row.sessions.length === b.row.sessions.length &&
    a.row.sessions.every((s, i) => s.session === b.row.sessions[i]!.session)
  );
}

export const LocationRow = React.memo(LocationRowView, sameRow);
