// A tinted, polite alert strip with one message: the shared block for warnings that sit inside a
// feature's layout (#2383, Constitution VIII). Plain React Native, one code path.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui/AppText";

export function NoticeBanner({ testID, text }: { testID: string; text: string }) {
  const theme = useTheme();
  return (
    <View
      testID={testID}
      accessible
      accessibilityRole="alert"
      accessibilityLiveRegion="polite"
      style={{ padding: spacing.sm, backgroundColor: theme.colors.errorContainer }}
    >
      <AppText role="caption" tone="onError">
        {text}
      </AppText>
    </View>
  );
}
