// One number of the page Token use, its share of the whole where it has one, and the bar beside them.
import React from "react";
import { Pressable, View } from "react-native";
import { AppText, ShareBar, type AppTextProps } from "../../../ui";
import { Tooltip } from "../../../ui/Tooltip";
import { useTranslator } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { formatPercent, formatTokens } from "./format";

export function Figure({ value, role, testID }: { value: number; role?: AppTextProps["role"]; testID?: string }) {
  const { locale } = useTranslator();
  const { shown, whole } = formatTokens(locale, value);
  const text = (
    <AppText role={role} testID={testID} accessibilityLabel={whole}>
      {shown}
    </AppText>
  );
  if (shown === whole) return text;
  return (
    <Tooltip title={whole}>
      <Pressable accessible={false}>{text}</Pressable>
    </Tooltip>
  );
}

export function Share({ value, total, label }: { value: number; total: number; label: string }) {
  const { locale, t } = useTranslator();
  const share = total > 0 ? value / total : 0;
  return (
    <View style={{ gap: spacing.xs }}>
      <Figure value={value} />
      <AppText role="caption" tone="muted">
        {t("tokenUse.percent", { percent: formatPercent(locale, share) })}
      </AppText>
      <ShareBar share={share} label={label} />
    </View>
  );
}
