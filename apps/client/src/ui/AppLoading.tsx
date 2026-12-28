// The kit's loading indicator (#3109 FR-008, R-STATE-2): a small mark and what is waited for, where it will be.
// Its name is announced politely. With reduced motion the mark stands still (R-MOTION-3).
import React from "react";
import { View } from "react-native";
import { ActivityIndicator, useTheme } from "react-native-paper";
import { useReducedMotion } from "../platform/reducedMotion";
import { spacing } from "../theme/tokens.generated";
import { AppIcon } from "./AppIcon";
import { AppText } from "./AppText";

export interface AppLoadingProps {
  /** What is waited for, in words: "Loading Users…". */
  label: string;
  testID?: string;
}

/** The moving mark and its still stand-in take the same room, in px. */
const MARK_SIZE = 20;

export function AppLoading({ label, testID }: AppLoadingProps) {
  const still = useReducedMotion();
  const { colors } = useTheme();
  const part = (name: string) => (testID ? `${testID}-${name}` : undefined);
  return (
    <View accessibilityLiveRegion="polite" testID={part("live")}>
      <View role="progressbar" accessible accessibilityLabel={label} aria-label={label} testID={testID}>
        {/* A progress bar is one thing to assistive technology: its name says what is inside. */}
        <View aria-hidden importantForAccessibility="no-hide-descendants" style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          {still ? <AppIcon testID={part("still")} name="timer-sand" size={MARK_SIZE} color={colors.onSurfaceVariant} /> : <ActivityIndicator size={MARK_SIZE} />}
          <View style={{ flexShrink: 1 }}>
            <AppText role="caption" tone="muted">
              {label}
            </AppText>
          </View>
        </View>
      </View>
    </View>
  );
}
