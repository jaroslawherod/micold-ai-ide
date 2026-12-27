// A value to copy (#1729 FR-021, shared with #2142's pairing link): the text in a selectable box and a
// Copy button. Where the browser refuses the clipboard the button says so and the text stays
// selected-able, so the user can copy it by hand. The value is shown only while this is mounted.
import React from "react";
import { View } from "react-native";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppButton } from "../../ui/AppButton";
import { AppText } from "../../ui/AppText";
import { useCopyOutcome } from "../../ui/useCopyOutcome";

export function CopyField({ label, value, testID }: { label: string; value: string; testID?: string }) {
  const t = useT();
  const { outcome, copy } = useCopyOutcome(value);
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      <AppText role="labelMedium">{label}</AppText>
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.sm }}>
        {/* `minWidth: 0`: a long command wraps beside the button instead of pushing past it. */}
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="code" selectable testID={testID ? `${testID}-value` : undefined}>
            {value}
          </AppText>
        </View>
        <AppButton emphasis="tonal" onPress={copy} label={t("copy.action")} accessibilityLabel={t("copy.label", { label })} />
      </View>
      {outcome === "copied" || outcome === "failed" ? (
        <AppText role="caption" tone={outcome === "failed" ? "danger" : "default"} accessibilityRole="alert" testID={testID ? `${testID}-status` : undefined}>
          {t(outcome === "copied" ? "copy.copied" : "copy.failed")}
        </AppText>
      ) : null}
    </View>
  );
}
