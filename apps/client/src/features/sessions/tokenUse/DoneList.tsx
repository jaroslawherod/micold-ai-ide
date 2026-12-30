// What became of the marked suggestions (#3141, US8): *Done*, with the medians before and after its
// day, and *Not useful*, both folded under the open ones.
import type { DoneRow, SuggestionRow, TokenRule } from "@micold/protocol";
import React, { useState } from "react";
import { AppTable, AppText, type AppTableColumn } from "../../../ui";
import { FoldToggle } from "../../../ui/FoldToggle";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import { useTranslator } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { isoDay } from "./DoneDialog";
import { Figure } from "./Figure";
import { Entry } from "./SuggestionEntry";
import { suggestionText } from "./what";

type Open = (rule: TokenRule, key: string) => void;

function OpenAgain({ what, id, onPress }: { what: string; id: string; onPress(): void }) {
  const { t } = useTranslator();
  return <OverflowMenu compact plain label={t("tokenUse.suggest.actions", { what })} testID={`token-use-mark-menu-${id}`} items={[{ id: "suggestion-open", label: t("tokenUse.suggest.open"), onPress }]} />;
}

/** A project compares its tasks, a coordinator its days, per turn. */
const COMPARED = {
  tasks: { per: "tokenUse.suggest.perTask", before: "tokenUse.suggest.beforeTasks", after: "tokenUse.suggest.afterTasks", missingBefore: "tokenUse.suggest.missingBeforeTasks", missingAfter: "tokenUse.suggest.missingAfterTasks", leftOut: "tokenUse.suggest.leftOutTasks" },
  days: { per: "tokenUse.suggest.perTurn", before: "tokenUse.suggest.beforeDays", after: "tokenUse.suggest.afterDays", missingBefore: "tokenUse.suggest.missingBeforeDays", missingAfter: "tokenUse.suggest.missingAfterDays", leftOut: "tokenUse.suggest.leftOutDays" },
} as const satisfies Record<string, Record<string, MessageId>>;

function Medians({ row, of }: { row: DoneRow; of: (typeof COMPARED)[keyof typeof COMPARED] }) {
  const { t } = useTranslator();
  const { before, after, missing_before, missing_after, left_out } = row.compare;
  const numbers = (id: string, label: string): AppTableColumn => ({ id, label, flex: 2, named: true, numeric: true });
  const line = (key: string, name: string, saving: number, total: number, weighted: number) => ({
    key,
    cells: [<AppText key="side">{name}</AppText>, <Figure key="saving" value={saving} />, <Figure key="total" value={total} />, <Figure key="weighted" value={weighted} />],
  });
  return (
    <>
      {before && after ? (
        <>
          <AppText role="caption">{t(of.per)}</AppText>
          <AppTable
            label={t(of.per)}
            columns={[{ id: "side", label: t("tokenUse.suggest.side"), flex: 3 }, numbers("saving", t("tokenUse.suggest.expected")), numbers("total", t("tokenUse.tokensColumn")), numbers("weighted", t("tokenUse.weighted"))]}
            rows={[
              line("before", t(of.before, { count: before.n }), before.saving, before.total, before.weighted),
              line("after", t(of.after, { count: after.n }), after.saving, after.total, after.weighted),
              line("difference", t("tokenUse.suggest.difference"), after.saving - before.saving, after.total - before.total, after.weighted - before.weighted),
            ]}
          />
        </>
      ) : null}
      {missing_before > 0 ? <AppText role="caption">{t(of.missingBefore, { count: missing_before })}</AppText> : null}
      {missing_after > 0 ? <AppText role="caption">{t(of.missingAfter, { count: missing_after })}</AppText> : null}
      {left_out > 0 ? <AppText role="caption">{t(of.leftOut, { count: left_out })}</AppText> : null}
    </>
  );
}

export function DoneList({ done, notUseful, coordinator, may, onOpen }: { done: readonly DoneRow[]; notUseful: readonly SuggestionRow[]; coordinator: boolean; may: boolean; onOpen: Open }) {
  const { t } = useTranslator();
  const [doneOpen, setDoneOpen] = useState(false);
  const [notOpen, setNotOpen] = useState(false);
  const entry = (kind: "done" | "notuseful", rule: TokenRule, key: string, children: React.ReactNode) => {
    const { what } = suggestionText(t, rule, key);
    const id = `${rule}-${key}`;
    return (
      <Entry key={id} testID={`token-use-${kind}-${id}`} title={what} menu={may ? <OpenAgain what={what} id={id} onPress={() => onOpen(rule, key)} /> : null}>
        {children}
      </Entry>
    );
  };
  return (
    <>
      {done.length ? <FoldToggle open={doneOpen} label={t("tokenUse.suggest.doneList", { count: done.length })} onToggle={() => setDoneOpen(!doneOpen)} /> : null}
      {doneOpen
        ? done.map((row) =>
            entry(
              "done",
              row.rule,
              row.key,
              <>
                <AppText role="caption">{t("tokenUse.suggest.doneOn", { date: isoDay(row.done_on) })}</AppText>
                {row.still_occurs ? <AppText role="caption">{t("tokenUse.suggest.stillOccurs")}</AppText> : null}
                <Medians row={row} of={coordinator ? COMPARED.days : COMPARED.tasks} />
              </>,
            ),
          )
        : null}
      {notUseful.length ? <FoldToggle open={notOpen} label={t("tokenUse.suggest.notUsefulList", { count: notUseful.length })} onToggle={() => setNotOpen(!notOpen)} /> : null}
      {notOpen ? notUseful.map((row) => entry("notuseful", row.rule, row.key, <AppText role="caption">{suggestionText(t, row.rule, row.key).change}</AppText>)) : null}
    </>
  );
}
