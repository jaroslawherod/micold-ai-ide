// The kit's text (#2381 M3, R-TYPE-1..4): a site picks a role by name, never a size or weight.
// Roles map to the type-scale roles of the rules doc; colour carries emphasis through `tone`.
import React, { type ReactNode } from "react";
import { Text, useTheme } from "react-native-paper";
import { monoFamily } from "../platform/fonts";

export type TextRole = "title" | "heading" | "body" | "bodyStrong" | "label" | "caption" | "code";
export type TextTone = "default" | "muted" | "danger" | "accent" | "onAccent";

const VARIANT = {
  title: "titleLarge",
  heading: "titleMedium",
  body: "bodyMedium",
  bodyStrong: "titleSmall",
  label: "labelLarge",
  caption: "bodySmall",
  code: "bodySmall",
} as const;

export interface AppTextProps {
  role?: TextRole;
  tone?: TextTone;
  children: ReactNode;
  numberOfLines?: number;
  ellipsizeMode?: "head" | "middle" | "tail" | "clip";
  selectable?: boolean;
  testID?: string;
}

export function AppText({ role = "body", tone = "default", children, numberOfLines, ellipsizeMode, selectable, testID }: AppTextProps) {
  const { colors } = useTheme();
  const color = { default: colors.onSurface, muted: colors.onSurfaceVariant, danger: colors.error, accent: colors.primary, onAccent: colors.onPrimary }[tone];
  return (
    <Text
      variant={VARIANT[role]}
      numberOfLines={numberOfLines}
      ellipsizeMode={ellipsizeMode}
      selectable={selectable}
      testID={testID}
      accessibilityRole={role === "title" || role === "heading" ? "header" : undefined}
      style={role === "code" ? { color, fontFamily: monoFamily } : { color }}
    >
      {children}
    </Text>
  );
}
