// One number of the page Token use, its share of the whole where it has one, and the bar beside them.
import React from "react";
import { Pressable, View } from "react-native";
import { AppText, ShareBar, useTableStacked, type AppTextProps } from "../../../ui";
import { Tooltip } from "../../../ui/Tooltip";
import { useTranslator } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { spacing } from "../../../theme/tokens.generated";
import { formatPercent, formatTokens } from "./format";

export function Figure({ value, role, testID }: { value: number; role?: AppTextProps["role"]; testID?: string }) {
  const { locale } = useTranslator();
  const { shown, whole } = formatTokens(locale, value);
  const text = (
    <AppText role={role} tabular testID={testID} accessibilityLabel={whole}>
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

/** A sentence with a number of tokens; where that is written compact, the whole one is its label and tooltip. */
export function TokensSentence({ id, tokens, values }: { id: MessageId; tokens: number; values?: Record<string, string> }) {
  const { locale, t } = useTranslator();
  const { shown, whole } = formatTokens(locale, tokens);
  const label = t(id, { ...values, tokens: whole });
  const text = <AppText accessibilityLabel={label}>{t(id, { ...values, tokens: shown })}</AppText>;
  if (shown === whole) return text;
  return (
    <Tooltip title={label} fit>
      <Pressable accessible={false}>{text}</Pressable>
    </Tooltip>
  );
}

export function Share({ value, total, label }: { value: number; total: number; label: string }) {
  const { locale, t } = useTranslator();
  const share = total > 0 ? value / total : 0;
  const stacked = useTableStacked();
  // As wide as the cell, or the bar's track would be only as wide as the words beside it.
  return (
    <View style={{ flexGrow: 1, alignSelf: "stretch", alignItems: stacked ? "flex-start" : "flex-end", gap: spacing.xs }}>
      <Figure value={value} />
      <AppText role="caption" tone="muted">
        {t("tokenUse.percent", { percent: formatPercent(locale, share) })}
      </AppText>
      <ShareBar share={share} label={label} />
    </View>
  );
}
