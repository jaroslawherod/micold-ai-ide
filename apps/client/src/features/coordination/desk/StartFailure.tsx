// Why a start was refused, said where it was asked (#2989 FR-015).
import React from "react";
import { View } from "react-native";
import { AppText } from "../../../ui";

export function StartFailure({ failure }: { failure: string | null }) {
  if (!failure) return null;
  return (
    <View accessibilityRole="alert">
      <AppText role="caption" tone="danger" testID="coordinator-failure">
        {failure}
      </AppText>
    </View>
  );
}
