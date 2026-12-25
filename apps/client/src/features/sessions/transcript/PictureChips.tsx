// The pictures of a message as chips, each with its remove button (#2061 T060): the composer's row, and
// the row of a waiting message being edited (#3001).
import React from "react";
import { View } from "react-native";
import { Chip } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { shape, spacing } from "../../../theme/tokens.generated";

export function PictureChips({ names, onDrop, disabled = false, testID, chipTestID }: { names: readonly string[]; onDrop(index: number): void; disabled?: boolean; testID: string; chipTestID: string }) {
  const t = useT();
  if (names.length === 0) return null;
  return (
    <View testID={testID} style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
      {names.map((name, i) => (
        <Chip key={`${i}-${name}`} testID={chipTestID} compact disabled={disabled} style={{ borderRadius: shape.small }} onClose={() => onDrop(i)} closeIconAccessibilityLabel={t("attach.remove", { name })}>
          {name}
        </Chip>
      ))}
    </View>
  );
}
