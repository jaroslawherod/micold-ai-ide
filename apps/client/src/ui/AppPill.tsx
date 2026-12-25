// The kit's pill (#2381 M5.3, the approved mockup's `.pill`): a state in one word, `shape.full` as a
// badge is. The container roles carry the tone and their `on` roles the text, so it reads at 4.5:1; the
// word, and an icon where there is one, say it without the colour (R-COLOR-4).
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { shape, spacing } from "../theme/tokens.generated";
import { AppIcon } from "./AppIcon";

export type PillTone = "neutral" | "success" | "warning" | "error";
export interface AppPillProps {
  label: string;
  tone?: PillTone;
  icon?: string;
  /** Announced as a status (`role="status"`). */
  status?: boolean;
  testID?: string;
  textTestID?: string;
  iconTestID?: string;
}

const ICON_SIZE = 16;

export function AppPill({ label, tone = "neutral", icon, status = false, testID, textTestID, iconTestID }: AppPillProps) {
  const { colors, extraColors } = useTheme<AppTheme>();
  const [fill, ink] = {
    neutral: [extraColors.surfaceContainer, colors.onSurfaceVariant],
    success: [extraColors.successContainer, extraColors.onSuccessContainer],
    warning: [extraColors.warningContainer, extraColors.onWarningContainer],
    error: [colors.errorContainer, colors.onErrorContainer],
  }[tone];
  return (
    <View
      testID={testID}
      {...(status ? { accessible: true, role: "status" as const } : {})}
      style={{
        flexDirection: "row",
        alignItems: "center",
        alignSelf: "center",
        flexShrink: 0,
        gap: spacing.xs,
        paddingHorizontal: spacing.sm,
        minHeight: 22,
        borderWidth: 1,
        borderColor: colors.outlineVariant,
        borderRadius: shape.full,
        backgroundColor: fill,
      }}
    >
      {icon ? <AppIcon testID={iconTestID} name={icon} size={ICON_SIZE} color={ink} /> : null}
      <Text testID={textTestID} variant="labelMedium" style={{ color: ink }}>
        {label}
      </Text>
    </View>
  );
}
