// A mark of an item, a board or a worker: an icon with words.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { AppIcon } from "../../ui/AppIcon";
import { AppText } from "../../ui/AppText";
import { spacing } from "../../theme/tokens.generated";

export function Mark({ icon, text, tone = "muted", testID }: { icon: string; text: string; tone?: "muted" | "danger"; testID?: string }) {
  const { colors } = useTheme();
  return (
    <View testID={testID} style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
      <AppIcon name={icon} size={16} color={tone === "danger" ? colors.error : colors.onSurfaceVariant} />
      <View style={{ flexShrink: 1 }}>
        <AppText role="caption" tone={tone}>
          {text}
        </AppText>
      </View>
    </View>
  );
}
