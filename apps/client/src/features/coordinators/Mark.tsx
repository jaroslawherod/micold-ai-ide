// A mark of an item, a board or a worker: an icon with words.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { AppIcon } from "../../components/AppIcon";
import { spacing } from "../../theme/tokens.generated";

export function Mark({ icon, text, colour, testID }: { icon: string; text: string; colour?: string; testID?: string }) {
  const theme = useTheme();
  return (
    <View testID={testID} style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
      <AppIcon name={icon} size={16} color={colour ?? theme.colors.onSurfaceVariant} />
      <Text variant="bodySmall" style={{ flexShrink: 1, ...(colour ? { color: colour } : {}) }}>
        {text}
      </Text>
    </View>
  );
}
