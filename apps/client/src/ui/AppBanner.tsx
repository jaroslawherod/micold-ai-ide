// The kit's banner (#2381 M3, R-BANNER-1, R-STATE-3): full width of its region, `shape.medium`, a status
// container fill with its text role, an icon (never colour alone, R-COLOR-4), one message line and at
// most one action. Errors are `role=alert`; the others a polite live region.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { shape, spacing } from "../theme/tokens.generated";
import { AppButton } from "./AppButton";
import { AppIcon } from "./AppIcon";

export type BannerTone = "info" | "warning" | "error" | "success";
export interface AppBannerProps {
  tone: BannerTone;
  text: string;
  action?: { label: string; onPress(): void; icon?: string; disabled?: boolean; loading?: boolean; testID?: string };
  testID: string;
}

const ICON = { info: "information-outline", warning: "alert-outline", error: "alert-circle-outline", success: "check-circle-outline" } as const;
const ICON_SIZE = 20;
/** The width the message keeps: an action that would squeeze it narrower takes a line of its own. */
const MESSAGE_BASIS = 200;

export function AppBanner({ tone, text, action, testID }: AppBannerProps) {
  const theme = useTheme<AppTheme>();
  const { colors, extraColors } = theme;
  const [fill, ink] = {
    info: [colors.secondaryContainer, colors.onSecondaryContainer],
    warning: [extraColors.warningContainer, extraColors.onWarningContainer],
    error: [colors.errorContainer, colors.onErrorContainer],
    success: [extraColors.successContainer, extraColors.onSuccessContainer],
  }[tone];
  return (
    <View
      testID={testID}
      accessible
      accessibilityRole={tone === "error" ? "alert" : undefined}
      accessibilityLiveRegion="polite"
      style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm, padding: spacing.sm, borderRadius: shape.medium, backgroundColor: fill }}
    >
      <AppIcon name={ICON[tone]} size={ICON_SIZE} color={ink} />
      <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: MESSAGE_BASIS, minWidth: 0 }}>
        <Text variant="bodyMedium" style={{ color: ink }}>
          {text}
        </Text>
      </View>
      {action ? (
        <View style={{ marginStart: "auto" }}>
          <AppButton {...action} emphasis="text" compact />
        </View>
      ) : null}
    </View>
  );
}
