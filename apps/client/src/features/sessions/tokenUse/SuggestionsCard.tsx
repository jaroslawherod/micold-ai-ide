// Suggested changes (#3141, US7, contracts/ui.md 4): up to 5, then all, each with its owner, what it
// would have saved and the way to its largest case; a project's or a coordinator's can be marked.
import type { SuggestionRow, TokenUseView } from "@micold/protocol";
import React, { useState } from "react";
import { View } from "react-native";
import { AppBanner, AppButton, AppPill, AppText } from "../../../ui";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import { TextLink } from "../../../ui/TextLink";
import { useTranslator } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { useApi } from "../../../platform/api/ApiProvider";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { DoneDialog } from "./DoneDialog";
import { DoneList } from "./DoneList";
import { evidenceTarget, showEvidence } from "./evidence";
import { TokensSentence } from "./Figure";
import { Entry } from "./SuggestionEntry";
import { Nothing, Section } from "./Section";
import { suggestionText } from "./what";

const FIRST = 5;

const OWNERS: Record<SuggestionRow["owner"], MessageId> = { micold: "tokenUse.source.micold", project: "tokenUse.suggest.owner.project", coordinator: "tokenUse.suggest.owner.coordinator" };

function Suggestion({ view, row, may, onDone, onNotUseful }: { view: TokenUseView; row: SuggestionRow; may: boolean; onDone(): void; onNotUseful(): void }) {
  const { t } = useTranslator();
  const { what, change } = suggestionText(t, row.rule, row.key);
  const found = row.tasks > 0 ? t("tokenUse.suggest.foundInTasks", { count: row.tasks }) : t("tokenUse.suggest.foundInSessions", { count: row.sessions });
  const label = row.evidence?.label;
  const target = evidenceTarget(view, row);
  const id = `${row.rule}-${row.key}`;
  return (
    <Entry
      testID={`token-use-suggestion-${id}`}
      title={what}
      beside={<AppPill label={t(OWNERS[row.owner])} />}
      menu={
        may ? (
          <OverflowMenu
            compact
            plain
            label={t("tokenUse.suggest.actions", { what })}
            testID={`token-use-suggestion-menu-${id}`}
            items={[
              { id: "suggestion-done", label: t("tokenUse.suggest.markDone"), onPress: onDone },
              { id: "suggestion-not-useful", label: t("tokenUse.suggest.notUseful"), onPress: onNotUseful },
            ]}
          />
        ) : null
      }
    >
      <AppText>{change}</AppText>
      <AppText role="caption">{label ? `${found} ${t("tokenUse.suggest.largest", { label })}` : found}</AppText>
      {/* A rebuild saves weighted tokens only: the plain count stays. */}
      {row.tokens > 0 ? (
        <TokensSentence role="caption" id="tokenUse.suggest.saving" numbers={{ tokens: row.tokens, weighted: row.weighted }} />
      ) : (
        <TokensSentence role="caption" id="tokenUse.suggest.savingWeighted" numbers={{ weighted: row.weighted }} />
      )}
      {target ? <TextLink label={t("tokenUse.suggest.evidence")} href={`#${target}`} onPress={() => showEvidence(target)} /> : null}
    </Entry>
  );
}

export function SuggestionsCard({ view, onMarked }: { view: TokenUseView; onMarked(): void }) {
  const { t } = useTranslator();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { kind } = view.subject;
  // Only a project's and a coordinator's are marked (FR-024).
  const may = mayChange && (kind === "project" || kind === "coordinator");
  const [all, setAll] = useState(false);
  const [dating, setDating] = useChangingState<SuggestionRow | null>(null);
  const [failed, setFailed] = useState(false);
  const mark = (rule: SuggestionRow["rule"], key: string, state: Parameters<typeof orchestrator.markSuggestion>[3]) => {
    setFailed(false);
    orchestrator.markSuggestion(view.subject, rule, key, state).then(onMarked, () => setFailed(true));
  };
  const rows = all ? view.suggestions : view.suggestions.slice(0, FIRST);
  return (
    <Section title={t("tokenUse.suggest.title")} help={t("tokenUse.help.suggestions")} testID="token-use-suggestions">
      {failed ? <AppBanner tone="error" testID="token-use-mark-failed" text={t("tokenUse.suggest.failed")} /> : null}
      {/* Without requests there is nothing to say of them, only of what was marked. */}
      {view.nothing ? null : view.suggestions.length === 0 ? <Nothing text={t("tokenUse.suggest.none")} /> : <AppText role="caption">{t("tokenUse.suggest.overlap")}</AppText>}
      {rows.map((row) => (
        <Suggestion key={`${row.rule}/${row.key}`} view={view} row={row} may={may} onDone={() => setDating(row)} onNotUseful={() => mark(row.rule, row.key, "not_useful")} />
      ))}
      {rows.length < view.suggestions.length ? (
        <View style={{ alignSelf: "flex-start" }}>
          <AppButton label={t("tokenUse.suggest.showAll", { count: view.suggestions.length })} onPress={() => setAll(true)} testID="token-use-suggestions-all" />
        </View>
      ) : null}
      <DoneList done={view.done} notUseful={view.not_useful} coordinator={kind === "coordinator"} may={may} onOpen={(rule, key) => mark(rule, key, "open")} />
      {dating ? (
        <DoneDialog
          what={suggestionText(t, dating.rule, dating.key).what}
          onDismiss={() => setDating(null)}
          onDone={(done) => {
            setDating(null);
            mark(dating.rule, dating.key, { done });
          }}
        />
      ) : null}
    </Section>
  );
}
