// The kit's empty state (#2989, R-STATE-1): what is so, a line on what it means, and at most one next step.
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { Icon, useTheme } from "react-native-paper";
import { spacing } from "../theme/tokens.generated";
import { AppButton } from "./AppButton";
import { AppText } from "./AppText";

export interface EmptyStateProps {
  title: string;
  text?: string;
  /** A MaterialCommunityIcons name. */
  icon?: string;
  action?: { label: string; onPress(): void; icon?: string; disabled?: boolean; testID?: string };
  /** Shown under the text: a progress mark, or a refusal. */
  children?: ReactNode;
  testID?: string;
}

export function EmptyState({ title, text, icon, action, children, testID }: EmptyStateProps) {
  const { colors } = useTheme();
  return (
    <View testID={testID} style={{ alignItems: "center", gap: spacing.sm, padding: spacing.lg }}>
      {icon ? <Icon source={icon} size={24} color={colors.onSurfaceVariant} /> : null}
      <AppText role="heading" align="center">{title}</AppText>
      {text ? <AppText role="caption" tone="muted" align="center">{text}</AppText> : null}
      {children}
      {action ? <AppButton emphasis="tonal" {...action} /> : null}
    </View>
  );
}
