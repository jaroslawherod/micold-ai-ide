// A value to copy (#1729 FR-021, shared with #2142's pairing link): the text in a selectable box and a
// Copy button. Where the browser refuses the clipboard the button says so and the text stays
// selected-able, so the user can copy it by hand. The value is shown only while this is mounted.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import { useT } from "../i18n/IntlProvider";
import { copyText } from "../platform/clipboard";
import { monoFamily } from "../platform/fonts";
import { spacing } from "../theme/tokens.generated";

type Outcome = "idle" | "copied" | "failed";

export function CopyField({ label, value, testID }: { label: string; value: string; testID?: string }) {
  const t = useT();
  const [outcome, setOutcome] = useState<Outcome>("idle");
  const copy = () => {
    copyText(value).then((ok) => setOutcome(ok ? "copied" : "failed"));
  };
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      <Text variant="labelMedium">{label}</Text>
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.sm }}>
        <Text selectable variant="bodySmall" testID={testID ? `${testID}-value` : undefined} style={{ flex: 1, fontFamily: monoFamily }}>
          {value}
        </Text>
        <Button compact mode="outlined" onPress={copy} accessibilityLabel={t("copy.label", { label })}>
          {t("copy.action")}
        </Button>
      </View>
      {outcome === "copied" ? (
        <Text variant="labelSmall" accessibilityRole="alert" testID={testID ? `${testID}-status` : undefined}>
          {t("copy.copied")}
        </Text>
      ) : null}
      {outcome === "failed" ? (
        <Text variant="labelSmall" accessibilityRole="alert" testID={testID ? `${testID}-status` : undefined}>
          {t("copy.failed")}
        </Text>
      ) : null}
    </View>
  );
}
