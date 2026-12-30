// The kit's text (#2381 M3, R-TYPE-1..4): a site picks a role by name, never a size or weight.
// Roles map to the type-scale roles of the rules doc; colour carries emphasis through `tone`.
import React, { type ReactNode } from "react";
import type { TextProps } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { monoFamily } from "../platform/fonts";

export type TextRole = "title" | "heading" | "body" | "bodyStrong" | "label" | "caption" | "code" | "bodyLarge" | "labelMedium" | "labelSmall";
export type TextTone = "default" | "muted" | "danger" | "accent" | "onAccent" | "onSelected" | "onSecondary" | "onError";

const VARIANT = {
  title: "titleLarge",
  heading: "titleMedium",
  body: "bodyMedium",
  bodyStrong: "titleSmall",
  label: "labelLarge",
  caption: "bodySmall",
  code: "bodySmall",
  // The transcript's message text and a chip's (rules doc, Type scale).
  bodyLarge: "bodyLarge",
  labelMedium: "labelMedium",
  // A badge-sized note, such as a row's status.
  labelSmall: "labelSmall",
} as const;

export interface AppTextProps extends Pick<TextProps, "accessibilityRole"> {
  role?: TextRole;
  tone?: TextTone;
  children: ReactNode;
  italic?: boolean;
  /** A table cell's alignment, as its author wrote it. */
  align?: "left" | "center" | "right";
  /** Digits of one width, so that numbers line up. */
  tabular?: boolean;
  numberOfLines?: number;
  ellipsizeMode?: "head" | "middle" | "tail" | "clip";
  selectable?: boolean;
  /** A heading's level (`accessibilityRole="header"`). */
  level?: number;
  /** The heading role by the web's name, as a `heading` query and a `role` selector find it. */
  heading?: boolean;
  /** What a screen reader says in place of the text, where the text alone is not enough. */
  accessibilityLabel?: string;
  /** A change of the text is announced politely. */
  live?: boolean;
  testID?: string;
}

export function AppText({ role = "body", tone = "default", children, italic = false, align, tabular = false, numberOfLines, ellipsizeMode, selectable, level, heading = false, testID, accessibilityRole, accessibilityLabel, live = false }: AppTextProps) {
  const { colors } = useTheme();
  const color = {
    default: colors.onSurface,
    muted: colors.onSurfaceVariant,
    danger: colors.error,
    accent: colors.primary,
    onAccent: colors.onPrimary,
    // Text on a filled surface: a selected row, a picked segment, an error strip.
    onSelected: colors.onPrimaryContainer,
    onSecondary: colors.onSecondaryContainer,
    onError: colors.onErrorContainer,
  }[tone];
  return (
    <Text
      variant={VARIANT[role]}
      numberOfLines={numberOfLines}
      ellipsizeMode={ellipsizeMode}
      selectable={selectable}
      testID={testID}
      accessibilityLabel={accessibilityLabel}
      accessibilityLiveRegion={live ? "polite" : undefined}
      accessibilityRole={accessibilityRole ?? (role === "title" || role === "heading" ? "header" : undefined)}
      aria-level={level}
      {...(heading ? { role: "heading" as const } : {})}
      style={{ color, ...(role === "code" ? { fontFamily: monoFamily } : {}), ...(italic ? { fontStyle: "italic" } : {}), ...(align ? { textAlign: align } : {}), ...(tabular ? { fontVariant: ["tabular-nums" as const] } : {}) }}
    >
      {children}
    </Text>
  );
}
