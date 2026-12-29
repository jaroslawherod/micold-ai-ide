// The page Token use (#3141, contracts/ui.md): one bar with the way back and the title, then the
// notes and a card for each section.
import type { TokenSubject, TokenUseView } from "@micold/protocol";
import React from "react";
import { ScrollView, View } from "react-native";
import { useTheme } from "react-native-paper";
import { AppBanner, AppText, EmptyState, ReadNote } from "../../../ui";
import { BACK_ICON, IconAction } from "../../../ui/IconAction";
import { useT } from "../../../i18n/IntlProvider";
import { useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { wireMessage } from "./format";
import { PartsCard } from "./PartsCard";
import { SessionsCard } from "./SessionsCard";
import { SourcesCard } from "./SourcesCard";
import { ToolsCard } from "./ToolsCard";
import { TotalCard } from "./TotalCard";
import { useTokenUse } from "./useTokenUse";

export interface TokenUsePageProps {
  subject: TokenSubject;
  /** How the sessions of a task are sorted: `total`, `started` or a part. */
  sort: string;
  onSort(sort: string): void;
  onBack(): void;
  onOpen(subject: TokenSubject): void;
}

export function TokenUsePage({ subject, sort, onSort, onBack, onOpen }: TokenUsePageProps) {
  const t = useT();
  const theme = useTheme();
  const { wide } = useLayout();
  const read = useTokenUse(subject);
  const view = read.value;
  const title = view?.name ? t("tokenUse.titleOf", { name: view.name }) : t("tokenUse.title");
  const gutter = wide ? spacing.xl : spacing.md;
  return (
    <View testID="token-use-page" style={{ flex: 1, backgroundColor: theme.colors.background }}>
      <View role="banner" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, paddingHorizontal: spacing.xs, minHeight: 64 }}>
        <IconAction icon={BACK_ICON} mirrored label={t("tokenUse.back")} onPress={onBack} testID="token-use-back" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="title" level={1} numberOfLines={1} testID="token-use-title">
            {title}
          </AppText>
        </View>
      </View>
      <ScrollView style={{ flex: 1 }} contentContainerStyle={{ padding: gutter, gap: spacing.lg }}>
        <ReadNote read={read} name={t("tokenUse.title")} testID="token-use" onRetry={read.reload} />
        {view ? <Content view={view} sort={sort} onSort={onSort} onOpen={onOpen} /> : null}
      </ScrollView>
    </View>
  );
}

function Content({ view, sort, onSort, onOpen }: { view: TokenUseView } & Pick<TokenUsePageProps, "sort" | "onSort" | "onOpen">) {
  const t = useT();
  if (view.nothing) return <EmptyState testID={`token-use-empty-${view.nothing}`} icon="chart-box-outline" title={t(wireMessage("empty", view.nothing))} text={t(wireMessage("emptyText", view.nothing))} />;
  return (
    <>
      {view.incomplete.map((i) => (
        <AppBanner key={`${i.session}/${i.reason}`} tone="warning" testID="token-use-incomplete" text={t(wireMessage("note", i.reason), { session: i.session })} />
      ))}
      {view.at_least ? <AppBanner tone="info" testID="token-use-at-least" text={t("tokenUse.note.atLeast")} /> : null}
      {view.removed ? <AppBanner tone="info" testID="token-use-removed" text={t("tokenUse.note.removed")} /> : null}
      <TotalCard total={view.total} subagents={view.subagents} />
      <PartsCard parts={view.parts} total={view.total.total} />
      <SourcesCard sources={view.sources} total={view.total.total} micoldOutputs={view.micold_tool_outputs} />
      <ToolsCard tools={view.tools} outputs={view.outputs} reads={view.reads} moreOutputs={view.more_outputs} moreReads={view.more_reads} />
      {view.subject.kind === "task" ? <SessionsCard rows={view.rows} sort={sort} onSort={onSort} onOpen={onOpen} /> : null}
    </>
  );
}
