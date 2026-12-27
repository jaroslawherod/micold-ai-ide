// One run of a worktree's Runs screen (#1956): the session's state, name, kind and effort. The row is
// one button that opens the session; an unavailable one (its daemon unreachable) is disabled and says so.
import React from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { marked, shownState } from "../../sessions/attention/attention";
import { useWorkerRow } from "../../sessions/attention/useWorkerRow";
import { sessionLabel } from "../../sessions/label";
import type { Run } from "./runs";
import en from "../../../i18n/en.json";
import type { MessageId } from "../../../i18n/catalog";
import { useT } from "../../../i18n/IntlProvider";
import { useFocusRing } from "../../../platform/focusRing";
import { spacing } from "../../../theme/tokens.generated";
import { stateLabel, StateIndicator } from "../../../ui/StateIndicator";

export interface RunRowProps {
  run: Run;
  onOpen: (id: SessionId) => void;
}

export function RunRow({ run, onOpen }: RunRowProps) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const { session, available } = run;
  const name = sessionLabel(session, t);
  const worker = useWorkerRow(session.id);
  const state = shownState(session, worker);
  const kind = t(session.kind === "terminal" ? "runs.kind.terminal" : "runs.kind.structured");
  const effortId = `effort.${session.effort ?? ""}`;
  const effort = session.effort ? (effortId in en ? t(effortId as MessageId) : session.effort) : undefined;
  const muted = { color: theme.colors.onSurfaceVariant };
  return (
    <Pressable
      testID="run-row"
      accessibilityRole="button"
      accessibilityLabel={t("runs.row", { name, kind, state: t(stateLabel(state)) })}
      accessibilityState={{ disabled: !available }}
      disabled={!available}
      focusable={available}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={() => onOpen(session.id)}
      style={({ pressed }) => [
        {
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: spacing.sm,
          minHeight: 48,
          paddingHorizontal: spacing.sm,
          paddingVertical: spacing.xs,
          borderRadius: 8,
          opacity: available ? 1 : 0.6,
        },
        pressed ? { backgroundColor: theme.colors.surfaceVariant } : null,
        ring.style,
      ]}
    >
      <StateIndicator state={state} />
      <Text testID="run-name" variant="bodyMedium" numberOfLines={1} style={{ flex: 1, minWidth: 120 }}>
        {name}
      </Text>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text testID="run-kind" variant="labelSmall" style={muted}>
          {kind}
        </Text>
        {effort ? (
          <Text testID="run-effort" variant="labelSmall" style={muted}>
            {t("runs.effort", { effort })}
          </Text>
        ) : null}
        {marked(session, worker) ? (
          <Text testID="run-attention" variant="labelSmall" style={{ color: theme.colors.tertiary }}>
            {t("runs.attention")}
          </Text>
        ) : null}
        {!available ? (
          <Text testID="run-unavailable" variant="labelSmall" style={muted}>
            {t("runs.unavailable")}
          </Text>
        ) : null}
      </View>
    </Pressable>
  );
}
