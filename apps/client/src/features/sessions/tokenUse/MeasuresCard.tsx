// Measurements for tuning (contracts/ui.md *Content* 8, US6): what a context starts with, how full it
// got, caches written again, subagents, failed calls and, for a task or a project, the CI fix rounds.
import type { Measures } from "@micold/protocol";
import React from "react";
import { View } from "react-native";
import { AppTable, AppText, type AppTableColumn } from "../../../ui";
import type { MessageId } from "../../../i18n/catalog";
import { useTranslator } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { evidenceRow } from "./evidence";
import { Figure, TokensSentence } from "./Figure";
import { EntryLine, Heading, Nothing, Section } from "./Section";
import { kindName, sourceName, wireMessage } from "./format";

const column = (id: string, label: string, flex: number, named = true): AppTableColumn => ({ id, label, flex, named });
const numbers = (id: string, label: string, flex: number): AppTableColumn => ({ ...column(id, label, flex), numeric: true });

const text = (key: string, value: string) => <AppText key={key}>{value}</AppText>;
const figure = (key: string, value: number) => <Figure key={key} value={value} />;

const TRIGGERS: Record<string, MessageId> = { auto: "tokenUse.trigger.auto", manual: "tokenUse.trigger.manual" };

/** One measurement: its heading, its table or the one line that says there is none, and what follows. */
function Part({ part, title, empty, columns, rows, more, children }: { part: string; title: MessageId; empty: MessageId; columns: AppTableColumn[]; rows: React.ReactNode[][]; more?: MessageId; children?: React.ReactNode }) {
  const { t } = useTranslator();
  return (
    <View testID={`token-use-${part}`} style={{ gap: spacing.sm }}>
      <Heading>{t(title)}</Heading>
      {children}
      {/* Two entries can be alike in all their words: the place in the list tells them apart. */}
      {rows.length === 0 ? <Nothing text={t(empty)} /> : <AppTable label={t(title)} columns={columns} rows={rows.map((cells, at) => ({ key: String(at), testID: evidenceRow(part, at), cells }))} />}
      {more ? (
        <AppText role="caption" tone="muted">
          {t(more)}
        </AppText>
      ) : null}
    </View>
  );
}

export function MeasuresCard({ measures: m, periodic, coordinator }: { measures: Measures; periodic: boolean; coordinator: boolean }) {
  const { t, formatDateTime } = useTranslator();
  const when = (key: string, at: number) => text(key, formatDateTime(new Date(at)));
  const estimated = (id: MessageId) => t("tokenUse.estimatedColumn", { column: t(id) });
  const cause = (name: string) => t(wireMessage("cause", name));
  return (
    <Section title={t("tokenUse.measures")} help={t("tokenUse.help.measures")} testID="token-use-measures">
      {periodic ? <EntryLine /> : null}
      <Part
        part="startup"
        title="tokenUse.startup"
        empty="tokenUse.noStartup"
        columns={[column("name", t("tokenUse.namedPart"), 4, false), column("source", t("tokenUse.sourceColumn"), 2), numbers("tokens", estimated("tokenUse.tokensColumn"), 2), column("use", t("tokenUse.use"), 1, false)]}
        rows={m.startup.map((s) => {
          const kind = kindName(t, s.part);
          return [
            text("name", s.name ? t("tokenUse.item", { kind, name: s.name }) : kind),
            text("source", sourceName(t, s.source, coordinator)),
            figure("tokens", s.tokens),
            s.not_used ? text("use", t("tokenUse.notUsed")) : null,
          ];
        })}
      />
      <Part
        part="context"
        title="tokenUse.context"
        empty="tokenUse.noCompactions"
        columns={[column("when", t("tokenUse.when"), 2, false), numbers("before", t("tokenUse.before"), 1), numbers("after", t("tokenUse.after"), 1), column("trigger", t("tokenUse.startedBy"), 2)]}
        rows={m.compactions.map((c) => [when("when", c.at), figure("before", c.before), figure("after", c.after), text("trigger", TRIGGERS[c.trigger] ? t(TRIGGERS[c.trigger]!) : c.trigger)])}
        more={m.more_compactions ? "tokenUse.onlyLatest" : undefined}
      >
        {m.peak ? <TokensSentence id="tokenUse.peak" numbers={{ tokens: m.peak.tokens }} values={{ at: formatDateTime(new Date(m.peak.at)) }} /> : <Nothing text={t("tokenUse.noContext")} />}
      </Part>
      <Part
        part="rebuilds"
        title="tokenUse.rebuilds"
        empty="tokenUse.noRebuilds"
        columns={[column("when", t("tokenUse.when"), 2, false), column("cause", t("tokenUse.cause"), 3), numbers("written", t("tokenUse.writtenAgain"), 1), column("owner", t("tokenUse.owner"), 2)]}
        rows={m.rebuilds.map((r) => [when("when", r.at), text("cause", cause(r.cause)), figure("written", r.tokens), text("owner", sourceName(t, r.owner, coordinator))])}
        more={m.more_rebuilds ? "tokenUse.onlyLargest" : undefined}
      >
        {m.rebuild_causes.length ? (
          <AppTable
            label={t("tokenUse.cause")}
            columns={[column("cause", t("tokenUse.cause"), 4, false), numbers("count", t("tokenUse.count"), 1), numbers("written", t("tokenUse.writtenAgain"), 2)]}
            rows={m.rebuild_causes.map((c) => ({ key: c.cause, cells: [text("cause", cause(c.cause)), figure("count", c.count), figure("written", c.tokens)] }))}
          />
        ) : null}
        {m.causes_at_least ? (
          <AppText role="caption" tone="muted">
            {t("tokenUse.causesAtLeast")}
          </AppText>
        ) : null}
      </Part>
      <Part
        part="agents"
        title="tokenUse.agents"
        empty="tokenUse.noAgents"
        columns={[column("type", t("tokenUse.agentType"), 2, false), column("model", t("tokenUse.agentModel"), 3), column("when", t("tokenUse.when"), 2), numbers("total", t("tokenUse.ownTokens"), 2), numbers("returned", estimated("tokenUse.returned"), 2)]}
        rows={m.agents.map((a) => [text("type", a.agent_type), text("model", a.model), when("when", a.at), figure("total", a.total), figure("returned", a.returned)])}
        more={m.more_agents ? "tokenUse.onlyLargest" : undefined}
      />
      <Part
        part="failed"
        title="tokenUse.failedCalls"
        empty="tokenUse.noFailed"
        columns={[column("tool", t("tokenUse.tool"), 3, false), numbers("failed", t("tokenUse.failed"), 1), numbers("tokens", estimated("tokenUse.sum"), 2)]}
        rows={m.failed.map((f) => [text("tool", f.tool), figure("failed", f.failed), figure("tokens", f.tokens)])}
      />
      {coordinator ? null : (
        <Part
          part="rounds"
          title="tokenUse.ciRounds"
          empty="tokenUse.noRounds"
          columns={[column("round", t("tokenUse.part"), 3, false), numbers("tokens", t("tokenUse.tokensColumn"), 2), numbers("weighted", t("tokenUse.weighted"), 2)]}
          rows={m.ci_rounds.map((r) => [text("round", t("tokenUse.round", { round: r.round })), figure("tokens", r.figures.total), figure("weighted", r.figures.weighted)])}
        />
      )}
    </Section>
  );
}
