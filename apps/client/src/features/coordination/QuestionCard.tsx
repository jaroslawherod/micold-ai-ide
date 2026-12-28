// A coordinator's question to the user (#2778 M4, #2989 FR-009): who asked and when, the question, and the
// answer by an option or in the user's own words. A question only the user answers takes words beside its
// options (BUG-2936); the field opens on its action there, and shows at once when there are no options. A
// coordinator's proposal has a body of its own (#2996), with the same place, title and end. A question for the
// go-ahead (#3072) takes its two answers and no words; it can close by itself while the user answers.
import React, { useEffect, useRef } from "react";
import { View } from "react-native";
import type { QuestionRow } from "@micold/protocol";
import { useDraft } from "../../platform/drafts";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { useKeptRequest } from "../../platform/api/useKeptRequest";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppButton, AppCard, AppText, AppTextField, CutText } from "../../ui";
import { RelativeTime } from "../../ui/RelativeTime";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { waitsForUser } from "./child";
import { projectLabel } from "./coordinatorCauseKey";
import { GoAheadBody, goAheadAnswer } from "./GoAheadBody";
import { ProposalBody } from "./ProposalBody";
import { closedText, questionTitle } from "./workerTuning";

export interface QuestionCardProps {
  question: QuestionRow;
  /** Who asked, in words. */
  asker: string;
  /** A new object brings the card into view with the keyboard on it, and is then told so. */
  focus?: { used?(): void };
  /** An answer is on its way, and it was taken. */
  onTry?(): void;
  onTaken?(): void;
  /** The answer to a proposal changed nothing: the question as it is now, which may have left the feed. */
  onLate?(question: QuestionRow): void;
  /** Lets go of an answered question that is shown only to say who answered first. */
  onSeen?(): void;
}

/** Closed without an answer: its trouble changed or cleared, or the setting returned the task. */
const closedByItself = (q: QuestionRow): boolean => !!q.go_ahead && q.status === "dismissed";

/** Who answered, and what; of a proposal, what became of it. */
export const answeredBy = (t: ReturnType<typeof useT>, q: QuestionRow): string =>
  q.proposal
    ? (closedText(t, q, q.proposal) ?? "")
    : closedByItself(q)
    ? t("question.goAhead.closed")
    : q.answered_by?.kind === "user"
    ? t("question.answeredBy.user", { name: q.answered_by.name ?? "", answer: q.go_ahead ? goAheadAnswer(t, q.answer ?? "") : (q.answer ?? "") })
    : t("question.answeredBy.coordinator", { answer: q.answer ?? "" });

export function QuestionCard({ question: q, asker, focus, onTry, onTaken, onLate, onSeen }: QuestionCardProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const coordinators = useSnapshot((s) => s.snapshot?.coordinators);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  // Outside the card, which goes with a hidden column or another view while its answer is on its way (3069).
  const request = useKeptRequest(q.request_id);
  const { busy, failure, run } = request;
  const card = useRef<React.ComponentRef<typeof View>>(null);
  useEffect(() => {
    if (!focus) return;
    (card.current as unknown as { focus?(): void } | null)?.focus?.();
    focus.used?.();
  }, [focus]);
  const id = q.request_id;
  const { proposal, go_ahead: goAhead } = q;
  const closed = closedByItself(q);
  const title = questionTitle(t, q, (identity) => projectLabel(identity, projects));
  // A half-typed answer outlives a remount of the page (#2989).
  const [text, setText] = useDraft(`answer:${id}`, "");
  const [own, setOwn] = useDraft(`answer-own:${id}`, false);
  const options = q.options.length > 0;
  const takesText = !goAhead && (!options || q.user_only === true);
  const answer = (value: { text: string } | { option: string }) => {
    onTry?.();
    run(
      () => orchestrator.answerQuestion(id, value),
      () => {
        setText("");
        setOwn(false);
        onTaken?.();
      },
    );
  };
  return (
    <View ref={card} tabIndex={-1} testID={`question-${id}`} role="group" accessibilityLabel={title}>
      <AppCard padding="sm">
        <View style={{ gap: spacing.sm }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
            <View style={{ flexShrink: 1, minWidth: 0 }}>
              <CutText role="caption" tone="muted" testID={`question-from-${id}`}>
                {asker}
              </CutText>
            </View>
            <RelativeTime at={q.created_at * 1000} testID={`question-time-${id}`} />
          </View>
          <AppText role="bodyStrong">{title}</AppText>
          {proposal ? <ProposalBody question={q} proposal={proposal} request={request} onTry={onTry} onAnswered={(now, taken) => (taken ? onTaken?.() : onLate?.(now))} /> : goAhead ? <GoAheadBody about={goAhead} testID={`question-go-ahead-${id}`} /> : q.body ? <AppText>{q.body}</AppText> : null}
          {(q.status === "answered" && !proposal) || closed ? (
            <AppText role="caption" tone="muted" testID={`question-answered-${id}`}>
              {answeredBy(t, q)}
            </AppText>
          ) : null}
          {q.status === "asker_gone" ? (
            <AppText role="caption" tone="muted" testID={`question-asker-gone-${id}`}>
              {t("question.askerGone")}
            </AppText>
          ) : null}
          {mayChange && q.status === "asker_gone" ? (
            <Row>
              <AppButton emphasis="tonal" disabled={busy} testID={`question-dismiss-${id}`} label={t("question.dismiss")} onPress={() => run(() => orchestrator.dismissQuestion(id), () => {})} />
            </Row>
          ) : null}
          {mayChange && !proposal && waitsForUser(q, coordinators) ? (
            <>
              {options ? (
                <Row>
                  {q.options.map((option) => {
                    const label = goAhead ? goAheadAnswer(t, option) : option;
                    return <AppButton key={option} emphasis="tonal" disabled={busy} label={label} accessibilityLabel={t("question.option", { option: label })} onPress={() => answer({ option })} />;
                  })}
                </Row>
              ) : null}
              {takesText && options && !own ? (
                <Row>
                  <AppButton label={t("desk.question.own")} testID={`question-own-${id}`} onPress={() => setOwn(true)} />
                </Row>
              ) : null}
              {takesText && (own || !options) ? (
                <>
                  <AppTextField multiline label={t("question.answerLabel")} value={text} onChangeText={setText} testID={`question-text-${id}`} />
                  <Row>
                    <AppButton emphasis="tonal" disabled={busy || text.trim() === ""} testID={`question-send-${id}`} label={t("question.send")} onPress={() => answer({ text })} />
                  </Row>
                </>
              ) : null}
            </>
          ) : null}
          {failure && !closed ? (
            <View accessibilityRole="alert">
              <AppText role="caption" tone="danger" testID={`question-failure-${id}`}>
                {t(failure)}
              </AppText>
            </View>
          ) : null}
          {(q.status === "answered" || closed || (proposal && q.status === "dismissed")) && onSeen && !busy ? (
            <Row>
              <AppButton label={t(proposal ? "proposal.hide" : "desk.question.seen")} testID={`question-seen-${id}`} onPress={() => {
                request.clear();
                onSeen();
              }} />
            </Row>
          ) : null}
        </View>
      </AppCard>
    </View>
  );
}

const Row = ({ children }: { children: React.ReactNode }) => <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>{children}</View>;
