// A tinted, polite alert strip with one message: the shared block for warnings that sit inside a
// feature's layout (#2383, Constitution VIII). Plain React Native, one code path.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { spacing } from "../../theme/tokens.generated";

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
      <Text variant="bodySmall" style={{ color: theme.colors.onErrorContainer }}>
        {text}
      </Text>
    </View>
  );
}
