// A section of the page Token use (contracts/ui.md *Content*): a card with one heading and a help
// button that says what the figures mean and what is an estimate.
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { AppCard, AppPopover, AppText } from "../../../ui";
import { IconAction } from "../../../ui/IconAction";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";

export function Section({ title, help, testID, children }: { title: string; help: string; testID: string; children: ReactNode }) {
  const t = useT();
  const about = t("tokenUse.about", { section: title });
  return (
    <AppCard testID={testID} gap="md">
      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: spacing.sm }}>
        <AppText role="heading" level={2}>
          {title}
        </AppText>
        <AppPopover label={about} anchor={({ ref, open, expanded }) => <IconAction ref={ref} compact icon="help-circle-outline" label={about} onPress={open} expanded={expanded} testID={`${testID}-help`} />}>
          <AppText>{help}</AppText>
        </AppPopover>
      </View>
      {children}
    </AppCard>
  );
}

/** A section without rows says so in one line. */
export const Nothing = ({ text }: { text: string }) => (
  <AppText role="caption" tone="muted">
    {text}
  </AppText>
);
