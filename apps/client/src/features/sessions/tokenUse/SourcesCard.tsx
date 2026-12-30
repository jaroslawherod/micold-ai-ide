// By source (contracts/ui.md *Content* 6): whose text filled the context, each source's named parts
// folded, the word *estimate* at each estimated figure.
import type { SourceItem, SourceRow } from "@micold/protocol";
import React, { useState } from "react";
import { View } from "react-native";
import { AppText, ShareBar } from "../../../ui";
import { FoldToggle } from "../../../ui/FoldToggle";
import { useTranslator } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { Figure } from "./Figure";
import { Nothing, Section } from "./Section";
import { formatPercent, formatTokens, kindName, shareOf, sourceName } from "./format";

function Estimate() {
  const { t } = useTranslator();
  return (
    <AppText role="caption" tone="muted">
      {t("tokenUse.estimate")}
    </AppText>
  );
}

const rowStyle = { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm } as const;

function Item({ item }: { item: SourceItem }) {
  const { t } = useTranslator();
  const kind = kindName(t, item.part);
  return (
    <View style={rowStyle}>
      {/* A long name wraps within the row instead of being cut off. */}
      <View style={{ flexShrink: 1, minWidth: 0 }}>
        <AppText>{item.name ? t("tokenUse.item", { kind, name: item.name }) : kind}</AppText>
      </View>
      <Figure value={item.figures.total} />
      {item.estimated ? <Estimate /> : null}
    </View>
  );
}

function Source({ row, total, coordinator }: { row: SourceRow; total: number; coordinator: boolean }) {
  const { locale, t } = useTranslator();
  const [open, setOpen] = useState(false);
  const name = sourceName(t, row.source, coordinator);
  const share = shareOf(row.figures.total, total);
  return (
    <View testID={`token-use-source-${row.source}`} style={{ gap: spacing.xs }}>
      <View style={rowStyle}>
        <AppText>{name}</AppText>
        <Figure value={row.figures.total} />
        <AppText role="caption" tone="muted">
          {t("tokenUse.percent", { percent: formatPercent(locale, share) })}
        </AppText>
        {row.items.some((i) => i.estimated) ? <Estimate /> : null}
      </View>
      <ShareBar share={share} label={name} />
      {row.items.length ? <FoldToggle open={open} label={t("tokenUse.namedParts", { source: name, count: row.items.length })} onToggle={() => setOpen(!open)} /> : null}
      {open ? row.items.map((item) => <Item key={`${item.part}/${item.thing}/${item.name}`} item={item} />) : null}
    </View>
  );
}

export function SourcesCard({ sources, total, micoldOutputs, coordinator }: { sources: readonly SourceRow[]; total: number; micoldOutputs: number; coordinator: boolean }) {
  const { locale, t } = useTranslator();
  const rows = sources.filter((s) => s.figures.total > 0);
  return (
    <Section title={t("tokenUse.sources")} help={t("tokenUse.help.sources")} testID="token-use-sources">
      {rows.length === 0 ? <Nothing text={t("tokenUse.noSources")} /> : null}
      {rows.map((row) => (
        <View key={row.source} style={{ gap: spacing.xs }}>
          <Source row={row} total={total} coordinator={coordinator} />
          {row.source === "micold" && micoldOutputs > 0 ? (
            <View testID="token-use-micold-outputs" style={rowStyle}>
              <AppText role="caption">{t("tokenUse.micoldOutputs", { tokens: formatTokens(locale, micoldOutputs).shown })}</AppText>
              <Estimate />
            </View>
          ) : null}
        </View>
      ))}
    </Section>
  );
}
