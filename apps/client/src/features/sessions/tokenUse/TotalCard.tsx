// The total (contracts/ui.md *Content* 3): the number, its kinds written out, the subagents' part.
import type { Figures } from "@micold/protocol";
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { AppText } from "../../../ui";
import { useTranslator } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { Figure } from "./Figure";
import { Section } from "./Section";
import { formatTokens } from "./format";

export function TotalCard({ total, subagents, children }: { total: Figures; subagents: Figures; children?: ReactNode }) {
  const { locale, t } = useTranslator();
  const kinds = [
    ["tokenUse.input", total.input],
    ["tokenUse.written", total.written],
    ["tokenUse.read", total.read],
    ["tokenUse.output", total.output],
    ["tokenUse.weighted", total.weighted],
  ] as const;
  return (
    <Section title={t("tokenUse.total")} help={t("tokenUse.help.total")} testID="token-use-total">
      <Figure value={total.total} role="heading" testID="token-use-total-number" />
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.md }}>
        {kinds.map(([id, value]) => (
          <View key={id}>
            <AppText role="caption" tone="muted">
              {t(id)}
            </AppText>
            <Figure value={value} />
          </View>
        ))}
      </View>
      {subagents.total > 0 ? (
        <AppText testID="token-use-subagents">{t("tokenUse.subagents", { tokens: formatTokens(locale, subagents.total).shown })}</AppText>
      ) : null}
      {children}
    </Section>
  );
}
