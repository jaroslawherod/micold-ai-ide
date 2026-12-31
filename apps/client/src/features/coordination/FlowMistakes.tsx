// The mistakes in a project's flow files (#3060 FR-022, #3061 FR-021): each with its file and line in the words of
// `micold-flow check`, and how many more there are. A refused start's card and the project's settings show the same.
import React from "react";
import type { FlowMistake } from "@micold/protocol";
import { AppSpan, AppText } from "../../ui";
import { useT } from "../../i18n/IntlProvider";

export function FlowMistakes({ mistakes, more = 0, testID }: { mistakes: readonly FlowMistake[]; more?: number; testID: string }) {
  const t = useT();
  return (
    <>
      {mistakes.map(({ file, line, reason }, at) => (
        <AppText key={at} role="caption" testID={`${testID}-${at}`}>
          <AppSpan code>{line == null ? file : `${file}:${line}`}</AppSpan>
          {`: ${reason}`}
        </AppText>
      ))}
      {more ? (
        <AppText role="caption" tone="muted">
          {t("board.flowRefusal.more", { count: more })}
        </AppText>
      ) : null}
    </>
  );
}
