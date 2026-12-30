// What a question for the user's go-ahead is about (#3072 FR-014): each pull request with its failed checks
// and its conflict. A check's page is what its reporter wrote, so only a safe address is a link.
import React from "react";
import { View } from "react-native";
import type { QuestionRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { safeLinkTarget } from "../../platform/linkPolicy";
import { openExternalLink } from "../../platform/openLink";
import { spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui";
import { TextLink } from "../../ui/TextLink";
import { ReviewTaskButton } from "../review/ReviewTaskButton";

export type GoAhead = NonNullable<QuestionRow["go_ahead"]>;

/** An answer of the question in the user's language; what is sent stays the orchestrator's. */
export const goAheadAnswer = (t: ReturnType<typeof useT>, answer: string): string =>
  answer === "Go on" ? t("question.goAhead.goOn") : answer === "Leave it" ? t("question.goAhead.leaveIt") : answer;

function Linked({ text, url }: { text: string; url?: string | null }) {
  return url && safeLinkTarget(url) !== null ? <TextLink label={text} href={url} onPress={() => openExternalLink(url)} /> : <AppText role="caption">{text}</AppText>;
}

export function GoAheadBody({ about, testID }: { about: GoAhead; testID: string }) {
  const t = useT();
  return (
    <View testID={testID} style={{ gap: spacing.sm }}>
      {about.prs.map((p) => (
        <View key={p.pr} style={{ gap: spacing.xs }}>
          <Linked text={p.pr} url={p.url} />
          {p.failed ? <AppText>{t(p.checks?.length ? "question.goAhead.failed" : "question.goAhead.failedUnnamed")}</AppText> : null}
          {(p.checks ?? []).map((c, at) => (
            <Linked key={`${at}:${c.name}`} text={c.name} url={c.url} />
          ))}
          {p.conflict ? <AppText>{p.base ? t("question.goAhead.conflict", { base: p.base }) : t("question.goAhead.conflictUnnamed")}</AppText> : null}
        </View>
      ))}
      <ReviewTaskButton task={about.task} />
    </View>
  );
}
