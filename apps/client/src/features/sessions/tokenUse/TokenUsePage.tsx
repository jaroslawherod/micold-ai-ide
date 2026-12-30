// The page Token use (#3141, contracts/ui.md): one bar with the way back and the title, then the
// notes and a card for each section.
import type { Period, TokenSubject, TokenUseView } from "@micold/protocol";
import React, { useRef } from "react";
import { ScrollView, View } from "react-native";
import { useTheme } from "react-native-paper";
import { AppBanner, AppText, EmptyState, ReadNote } from "../../../ui";
import { BACK_ICON, IconAction } from "../../../ui/IconAction";
import { useT } from "../../../i18n/IntlProvider";
import { useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { Beside } from "./Beside";
import { wireMessage } from "./format";
import { MeasuresCard } from "./MeasuresCard";
import { PartsCard } from "./PartsCard";
import { PeriodField } from "./PeriodField";
import { SourcesCard } from "./SourcesCard";
import { SuggestionsCard } from "./SuggestionsCard";
import { ToolsCard } from "./ToolsCard";
import { TotalCard } from "./TotalCard";
import { UseList } from "./UseList";
import { useTokenUse } from "./useTokenUse";

/** The parts that only a coordinator's turns have: its session's page is known by them. */
const COORDINATOR_PARTS = ["user", "worker_questions", "worker_reports", "returned_work", "other_events", "start"];

export interface TokenUsePageProps {
  subject: TokenSubject;
  /** Of a project or a coordinator; the others show all. */
  period: Period;
  onPeriod(period: Period): void;
  /** How the tasks and sessions are sorted: `total`, `started` or a part. */
  sort: string;
  onSort(sort: string): void;
  onBack(): void;
  onOpen(subject: TokenSubject): void;
}

export function TokenUsePage({ subject, period, onPeriod, sort, onSort, onBack, onOpen }: TokenUsePageProps) {
  const t = useT();
  const theme = useTheme();
  const { wide } = useLayout();
  const periodic = subject.kind === "project" || subject.kind === "coordinator";
  const read = useTokenUse(subject, periodic ? period : "all");
  const view = read.value;
  // At phone width beside the period there is room for the name alone.
  const title = !view?.name ? t("tokenUse.title") : periodic && !wide ? view.name : t("tokenUse.titleOf", { name: view.name });
  const gutter = wide ? spacing.xl : spacing.md;
  return (
    <View testID="token-use-page" style={{ flex: 1, backgroundColor: theme.colors.background }}>
      <View role="banner" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, paddingHorizontal: spacing.xs, minHeight: 64 }}>
        <IconAction icon={BACK_ICON} mirrored label={t("tokenUse.back")} onPress={onBack} testID="token-use-back" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="title" level={1} numberOfLines={wide ? 1 : 2} testID="token-use-title">
            {title}
          </AppText>
        </View>
        {periodic ? <PeriodField period={period} onPeriod={onPeriod} compact={!wide} /> : null}
      </View>
      <ScrollView style={{ flex: 1 }} contentContainerStyle={{ padding: gutter, gap: spacing.lg }}>
        <ReadNote read={read} name={t("tokenUse.title")} testID="token-use" onRetry={read.reload} />
        {view ? <Content view={view} periodic={periodic} sort={sort} onSort={onSort} onOpen={onOpen} onMarked={read.reload} /> : null}
      </ScrollView>
    </View>
  );
}

function Content({ view, periodic, sort, onSort, onOpen, onMarked }: { view: TokenUseView; periodic: boolean; onMarked(): void } & Pick<TokenUsePageProps, "sort" | "onSort" | "onOpen">) {
  const t = useT();
  const handedOut = useRef<React.ComponentRef<typeof View>>(null);
  // The DOM's own, which React Native's types do not name.
  const showTasks = () => (handedOut.current as unknown as { scrollIntoView?(): void } | null)?.scrollIntoView?.();
  const { kind } = view.subject;
  const coordinator = kind === "coordinator" || view.parts.some((p) => COORDINATOR_PARTS.includes(p.part));
  if (view.nothing) {
    // What was marked outlives the period: it stays where a mark is taken back.
    const marked = view.nothing === "none_in_period" && view.done.length + view.not_useful.length > 0;
    return (
      <>
        <EmptyState testID={`token-use-empty-${view.nothing}`} icon="chart-box-outline" title={t(wireMessage("empty", view.nothing))} text={t(wireMessage("emptyText", view.nothing))} />
        {marked ? <SuggestionsCard view={view} onMarked={onMarked} /> : null}
      </>
    );
  }
  return (
    <>
      {view.incomplete.map((i) => (
        <AppBanner key={`${i.session}/${i.reason}`} tone="warning" testID="token-use-incomplete" text={t(wireMessage("note", i.reason), { session: i.session })} />
      ))}
      {view.at_least ? <AppBanner tone="info" testID="token-use-at-least" text={t("tokenUse.note.atLeast")} /> : null}
      {view.removed ? <AppBanner tone="info" testID="token-use-removed" text={t("tokenUse.note.removed")} /> : null}
      <TotalCard total={view.total} subagents={view.subagents}>
        <Beside view={view} onOpen={onOpen} onShowTasks={showTasks} />
      </TotalCard>
      <SuggestionsCard view={view} onMarked={onMarked} />
      <PartsCard parts={view.parts} total={view.total.total} coordinator={coordinator} />
      <SourcesCard sources={view.sources} total={view.total.total} micoldOutputs={view.micold_tool_outputs} coordinator={coordinator} />
      <ToolsCard tools={view.tools} outputs={view.outputs} reads={view.reads} moreOutputs={view.more_outputs} moreReads={view.more_reads} periodic={periodic} />
      <MeasuresCard measures={view.measures} periodic={periodic} coordinator={coordinator} />
      {kind === "session" ? null : <UseList of={kind} rows={view.rows} unlisted={view.rows_left} sort={sort} onSort={onSort} onOpen={onOpen} handedOutRef={handedOut} />}
    </>
  );
}
