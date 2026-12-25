// The assistant's avatar in the transcript (2296 FR-001): the Micold mark, once per run of assistant
// entries. Decorative: the group carries the role's accessible name.
import React from "react";
import { View } from "react-native";
import { MicoldMark } from "../../../ui/MicoldMark";

export const AVATAR_SIZE = 24;

export function AvatarMark() {
  return (
    <View testID="avatar-mark" accessibilityElementsHidden importantForAccessibility="no-hide-descendants" aria-hidden>
      <MicoldMark size={AVATAR_SIZE} testID="avatar-mark-glyph" />
    </View>
  );
}
