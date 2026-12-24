// The Micold mark (BUG-2231): a small original drawing made of Views in theme colours, so it needs no
// image asset or SVG dependency and renders alike on web and native. A rounded primary tile with an
// on-primary ring and dot. Decorative: the link around it carries the name.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";

export const MICOLD_MARK_SIZE = 28;

export function MicoldMark({ size = MICOLD_MARK_SIZE, testID = "micold-mark" }: { size?: number; testID?: string }) {
  const theme = useTheme();
  const ring = Math.round(size * 0.6);
  const dot = Math.round(size * 0.22);
  return (
    <View
      testID={testID}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      aria-hidden
      style={{ width: size, height: size, borderRadius: Math.round(size * 0.3), backgroundColor: theme.colors.primary, alignItems: "center", justifyContent: "center" }}
    >
      <View style={{ width: ring, height: ring, borderRadius: ring / 2, borderWidth: 2, borderColor: theme.colors.onPrimary, alignItems: "center", justifyContent: "center" }}>
        <View style={{ width: dot, height: dot, borderRadius: dot / 2, backgroundColor: theme.colors.onPrimary }} />
      </View>
    </View>
  );
}
