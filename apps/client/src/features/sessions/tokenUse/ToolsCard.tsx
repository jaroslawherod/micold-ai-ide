// Tool outputs (contracts/ui.md *Content* 7): a second view of the same tokens, by tool, the largest
// outputs and the files read again.
import type { EntryRow, ToolRow } from "@micold/protocol";
import React from "react";
import { AppTable, AppText, type AppTableColumn } from "../../../ui";
import { useTranslator } from "../../../i18n/IntlProvider";
import { Figure } from "./Figure";
import { Nothing, Section } from "./Section";

const column = (id: string, label: string, flex: number, named = true): AppTableColumn => ({ id, label, flex, named });

const figure = (key: string, value: number) => <Figure key={key} value={value} />;

const text = (key: string, value: string) => <AppText key={key}>{value}</AppText>;

export interface ToolsCardProps {
  tools: readonly ToolRow[];
  outputs: readonly EntryRow[];
  reads: readonly EntryRow[];
  moreOutputs: boolean;
  moreReads: boolean;
}

export function ToolsCard({ tools, outputs, reads, moreOutputs, moreReads }: ToolsCardProps) {
  const { t, formatDateTime } = useTranslator();
  const Heading = ({ children }: { children: string }) => (
    <AppText role="bodyStrong" level={3} heading>
      {children}
    </AppText>
  );
  const more = (
    <AppText role="caption" tone="muted">
      {t("tokenUse.onlyLargest")}
    </AppText>
  );
  const key = (e: EntryRow) => `${e.session}/${e.at}/${e.tool}/${e.label}`;
  return (
    <Section title={t("tokenUse.tools")} help={t("tokenUse.help.tools")} testID="token-use-tools">
      <AppText role="caption">{t("tokenUse.secondView")}</AppText>
      {tools.length === 0 ? (
        <Nothing text={t("tokenUse.noTools")} />
      ) : (
        <AppTable
          label={t("tokenUse.tools")}
          columns={[
            column("tool", t("tokenUse.tool"), 2, false),
            column("calls", t("tokenUse.calls"), 1),
            column("failed", t("tokenUse.failed"), 1),
            column("added", t("tokenUse.added"), 1),
            column("carried", t("tokenUse.carried"), 1),
            column("sum", t("tokenUse.sum"), 2),
          ]}
          rows={tools.map((r) => ({ key: r.tool, cells: [text("tool", r.tool), figure("calls", r.calls), figure("failed", r.failed), figure("added", r.added), figure("carried", r.carried), figure("sum", r.sum)] }))}
        />
      )}
      <Heading>{t("tokenUse.outputs")}</Heading>
      {outputs.length === 0 ? (
        <Nothing text={t("tokenUse.noOutputs")} />
      ) : (
        <AppTable
          testID="token-use-outputs"
          label={t("tokenUse.outputs")}
          columns={[
            column("tool", t("tokenUse.tool"), 1, false),
            column("ranOn", t("tokenUse.ranOn"), 4, false),
            column("size", t("tokenUse.size"), 1),
            column("requests", t("tokenUse.requests"), 1),
            column("carried", t("tokenUse.carried"), 1),
            column("weighted", t("tokenUse.weighted"), 1),
            column("began", t("tokenUse.began"), 2),
          ]}
          rows={outputs.map((e) => ({
            key: key(e),
            cells: [text("tool", e.tool), text("ranOn", e.label), figure("size", e.tokens), figure("requests", e.requests), figure("carried", e.carried), figure("weighted", e.weighted), text("began", formatDateTime(new Date(e.at)))],
          }))}
        />
      )}
      {moreOutputs ? more : null}
      <Heading>{t("tokenUse.reads")}</Heading>
      {reads.length === 0 ? (
        <Nothing text={t("tokenUse.noReads")} />
      ) : (
        <AppTable
          testID="token-use-reads"
          label={t("tokenUse.reads")}
          columns={[
            column("ranOn", t("tokenUse.ranOn"), 4, false),
            column("times", t("tokenUse.readTimes"), 1),
            column("size", t("tokenUse.size"), 1),
            column("requests", t("tokenUse.requests"), 1),
            column("carried", t("tokenUse.carried"), 1),
          ]}
          rows={reads.map((e) => ({ key: key(e), cells: [text("ranOn", e.label), figure("times", e.reads), figure("size", e.tokens), figure("requests", e.requests), figure("carried", e.carried)] }))}
        />
      )}
      {moreReads ? more : null}
    </Section>
  );
}
