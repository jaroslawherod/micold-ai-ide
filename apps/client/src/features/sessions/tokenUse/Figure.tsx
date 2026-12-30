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

/** A sentence with numbers of tokens, by their names in the message; where one is written compact, the whole ones are its label and tooltip. */
export function TokensSentence({ id, numbers, values, role, testID }: { id: MessageId; numbers: Record<string, number>; values?: Record<string, string>; role?: AppTextProps["role"]; testID?: string }) {
  const { locale, t } = useTranslator();
  const made = Object.entries(numbers).map(([name, n]) => [name, formatTokens(locale, n)] as const);
  const say = (of: "shown" | "whole") => t(id, { ...values, ...Object.fromEntries(made.map(([name, f]) => [name, f[of]])) });
  const label = say("whole");
  const text = (
    <AppText role={role} testID={testID} accessibilityLabel={label}>
      {say("shown")}
    </AppText>
  );
  if (made.every(([, f]) => f.shown === f.whole)) return text;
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
