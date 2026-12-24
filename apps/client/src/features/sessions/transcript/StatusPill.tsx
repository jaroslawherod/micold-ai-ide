// A run's status as a pill (2296 FR-004, FR-009): an icon and the word, never colour alone. Colours
// come from the theme.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { RunStatus } from "./runStatus";
import { useT } from "../../../i18n/IntlProvider";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppIcon } from "../../../ui/AppIcon";

const ICON: Record<RunStatus, string> = { running: "progress-clock", idle: "sleep", needsAnswer: "help-circle-outline", ended: "check-circle-outline", disconnected: "wifi-off" };

export function StatusPill({ status }: { status: RunStatus }) {
  const t = useT();
  const theme = useTheme();
  const colour = status === "needsAnswer" ? theme.colors.tertiary : status === "disconnected" ? theme.colors.error : theme.colors.onSurfaceVariant;
  return (
    <View accessible testID="status-pill" role="status" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, borderWidth: 1, borderColor: colour, borderRadius: shape.full, paddingHorizontal: spacing.sm, paddingVertical: spacing.xs, flexShrink: 0 }}>
      <AppIcon testID={`status-pill-icon-${ICON[status]}`} name={ICON[status]} size={16} color={colour} />
      <Text variant="labelMedium" style={{ color: colour }}>
        {t(`runStatus.${status}`)}
      </Text>
    </View>
  );
}
