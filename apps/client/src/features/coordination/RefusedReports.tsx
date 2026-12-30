// The pull requests of a task that were not accepted because steps of its flow did not pass for their commit (#3061
// FR-016): which, for which commit and what is missing, on the card without opening anything. What a worker said of a
// step stays as it is.
import React from "react";
import type { StepKnown, TaskRow } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { AppText } from "../../ui";
import { Refusal } from "./StartRefusal";
import { WithCommit } from "./stepTexts";

const KNOWN_KEY: Record<Exclude<StepKnown["kind"], "other_commit" | "uncommitted">, MessageId> = {
  never_ran: "board.refusedReport.known.neverRan",
  under_way: "board.refusedReport.known.underWay",
  failed: "board.refusedReport.known.failed",
  stopped: "board.refusedReport.known.stopped",
};

function Known({ known }: { known: StepKnown }) {
  const t = useT();
  switch (known.kind) {
    case "other_commit": {
      const passed = known.result === "passed";
      if (!known.commit) return <>{t(passed ? "board.refusedReport.known.passedOther" : "board.refusedReport.known.didNotApplyOther")}</>;
      return <WithCommit t={t} id={passed ? "board.refusedReport.known.passedOtherNamed" : "board.refusedReport.known.didNotApplyOtherNamed"} commit={known.commit} />;
    }
    case "uncommitted":
      return <>{t(known.result === "passed" ? "board.refusedReport.known.passedUncommitted" : "board.refusedReport.known.didNotApplyUncommitted")}</>;
    default: {
      const text = t(KNOWN_KEY[known.kind]);
      if (!("reason" in known) || !known.reason) return <>{text}</>;
      const reason = known.cut ? t("board.steps.cut", { text: known.reason }) : known.reason;
      return <>{t("board.refusedReport.known.why", { known: text, reason })}</>;
    }
  }
}

export function RefusedReports({ task }: { task: TaskRow }) {
  const t = useT();
  const goesOn = task.phase === "ci" || task.phase === "review_ship";
  return (
    <>
      {(task.refused_reports ?? []).map(({ repository, number, commit, missing }) => {
        const pr = `${repository}#${number}`;
        return (
          <Refusal key={pr} title={t("board.refusedReport.title", { pr })} testID={`task-refused-${task.id}-${pr}`}>
            <AppText role="caption">
              <WithCommit t={t} id="board.refusedReport.commit" commit={commit} />
            </AppText>
            {missing.map((step) => (
              <AppText key={step.id} role="caption">
                {t("board.refusedReport.step", { action: step.action, name: step.name })}
                <Known known={step.known} />
              </AppText>
            ))}
            <AppText role="caption" tone="muted">
              {t(goesOn ? "board.refusedReport.next.goesOn" : "board.refusedReport.next.runs")}
            </AppText>
          </Refusal>
        );
      })}
    </>
  );
}
