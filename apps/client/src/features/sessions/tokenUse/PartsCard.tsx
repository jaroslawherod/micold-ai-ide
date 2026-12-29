// By part of the work (contracts/ui.md *Content* 5), the CI fixes with a row for each round.
import type { PartRow } from "@micold/protocol";
import React from "react";
import { AppTable, AppText, type AppTableColumn } from "../../../ui";
import { useT } from "../../../i18n/IntlProvider";
import { Figure, Share } from "./Figure";
import { Nothing, Section } from "./Section";
import { partLines, partName } from "./format";

/** The parts of a coordinator's work, whose rows also say how many turns they had. */
const COORDINATOR_PARTS = ["user", "worker_questions", "worker_reports", "returned_work", "other_events", "start"];

export function PartsCard({ parts, total }: { parts: readonly PartRow[]; total: number }) {
  const t = useT();
  const lines = partLines(parts);
  const turns = lines.some((l) => COORDINATOR_PARTS.includes(l.part));
  const column = (id: string, label: string, flex: number, named = true): AppTableColumn => ({ id, label, flex, named });
  const columns = [
    column("part", t("tokenUse.part"), 2, false),
    ...(turns ? [{ ...column("turns", t("tokenUse.turns"), 1), numeric: true }] : []),
    column("models", t("tokenUse.models"), 3),
    { ...column("tokens", t("tokenUse.tokensColumn"), 2), numeric: true },
    { ...column("weighted", t("tokenUse.weighted"), 2), numeric: true },
  ];
  return (
    <Section title={t("tokenUse.parts")} help={t("tokenUse.help.parts")} testID="token-use-parts">
      {lines.length === 0 ? (
        <Nothing text={t("tokenUse.noParts")} />
      ) : (
        <AppTable
          label={t("tokenUse.parts")}
          columns={columns}
          rows={lines.map((l) => {
            const name = l.round === null ? partName(t, l.part) : t("tokenUse.round", { round: l.round });
            const models = l.models.map((m) => (m.effort ? t("tokenUse.model", { model: m.model, effort: m.effort }) : m.model));
            return {
              key: l.key,
              testID: `token-use-part-${l.key}`,
              cells: [
                <AppText key="part" role={l.round === null ? "body" : "caption"}>
                  {name}
                </AppText>,
                ...(turns ? [<Figure key="turns" value={l.turns} />] : []),
                models.length ? (
                  <AppText key="models" role="caption">
                    {models.join("; ")}
                  </AppText>
                ) : null,
                <Share key="tokens" value={l.total} total={total} label={name} />,
                <Figure key="weighted" value={l.weighted} />,
              ],
            };
          })}
        />
      )}
    </Section>
  );
}
