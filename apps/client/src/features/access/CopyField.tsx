// A value to copy (#1729 FR-021, shared with #2142's pairing link): the text in a selectable box and a
// Copy button. Where the browser refuses the clipboard the button says so and the text stays
// selected-able, so the user can copy it by hand. The value is shown only while this is mounted.
import React from "react";
import { View } from "react-native";
import { AppButton, AppText } from "../../ui";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useCopyOutcome } from "../../ui/useCopyOutcome";

export function CopyField({ label, value, testID }: { label: string; value: string; testID?: string }) {
  const t = useT();
  const { outcome, copy } = useCopyOutcome(value);
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      <AppText role="bodyStrong">{label}</AppText>
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.sm }}>
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="code" selectable testID={testID ? `${testID}-value` : undefined}>
            {value}
          </AppText>
        </View>
        <AppButton label={t("copy.action")} emphasis="tonal" onPress={copy} accessibilityLabel={t("copy.label", { label })} />
      </View>
      {outcome === "copied" ? (
        <AppText role="caption" tone="muted" accessibilityRole="alert" testID={testID ? `${testID}-status` : undefined}>
          {t("copy.copied")}
        </AppText>
      ) : null}
      {outcome === "failed" ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={testID ? `${testID}-status` : undefined}>
          {t("copy.failed")}
        </AppText>
      ) : null}
    </View>
  );
}
