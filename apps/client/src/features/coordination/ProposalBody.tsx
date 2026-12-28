// A coordinator's proposal to change how a project's workers run, inside its question's card (#2996 FR-008 to
// FR-010): what changes and why, what was measured, whom it reaches, and the answer in place. The note goes
// with a decline only, so it has no send button and holds a confirmation back while it has text (D60). An
// answer that comes too late says what became of the proposal; the card then has no buttons. What an answer
// came to is told by the proposal of now: an unclear one is being stored until the feed has it open again.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { ProposalAnswer, ProposalOutcome, QuestionRow, WorkerProposal } from "@micold/protocol";
import { useDraft } from "../../platform/drafts";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import type { useKeptRequest } from "../../platform/api/useKeptRequest";
import { useNow } from "../../platform/useNow";
import { useTranslator } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, AppButton, AppText, AppTextField } from "../../ui";
import { FoldToggle } from "../../ui/FoldToggle";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { affectsText, closedText, evidenceText, keptOpenText, settingName, valueText } from "./workerTuning";

/** The longest note, as the orchestrator takes it. */
const NOTE_MAX = 2000;
/** A reason longer than this is folded to its first lines. */
const REASON_FOLDS_AT = 280;
const REASON_LINES = 4;

export interface ProposalBodyProps {
  question: QuestionRow;
  proposal: WorkerProposal;
  request: ReturnType<typeof useKeptRequest>;
  onTry?(): void;
  /** What the answer made of the question; `taken` when it was this answer that closed it. */
  onAnswered?(question: QuestionRow, taken: boolean): void;
}

type Came = { outcome: ProposalOutcome; question: QuestionRow };

const isOver = (state: WorkerProposal["state"]) => state !== "open" && state !== "applying";

export function ProposalBody({ question: fed, proposal, request, onTry, onAnswered }: ProposalBodyProps) {
  const { t, formatSince } = useTranslator();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const now = useNow();
  // What the last answer came to, and whether the proposal was seen being stored since it was given.
  // Kept with the answer's request: it can come while the card is gone.
  const [came, setCame] = useDraft<Came | null>(`proposal-came:${proposal.id}`, null);
  const [stored, setStored] = useDraft(`proposal-stored:${proposal.id}`, false);
  // An answer that came while the card was gone: the feed is past what it said by now.
  const [cameBefore] = useState(came);
  useEffect(() => {
    if (proposal.state === "applying") setStored(true);
  }, [proposal.state, setStored]);
  // Over is final: an answer that says so is ahead of the feed.
  const question = came?.question.proposal && isOver(came.question.proposal.state) ? came.question : fed;
  const p = question.proposal ?? proposal;
  const [note, setNote] = useDraft(`proposal-note:${p.id}`, "");
  const [whole, setWhole] = useState(false);
  const [asked, setAsked] = useDraft<ProposalAnswer | null>(`proposal-answer:${proposal.id}`, null);
  const { busy, run } = request;
  const written = note.trim();
  const tooLong = written.length > NOTE_MAX;
  const long = p.reason.length > REASON_FOLDS_AT;
  const to = valueText(t, p.setting, p.new_value);
  const change = t("proposal.change", { setting: settingName(t, p.setting), value: to });
  const said = closedText(t, question, p) ?? (came ? keptOpenText(t, came.outcome, stored || came === cameBefore || came.question.proposal?.state === "open") : undefined);
  const answer = (value: ProposalAnswer) => {
    setAsked(value);
    setCame(null);
    setStored(false);
    onTry?.();
    run(
      () => orchestrator.answerWorkerProposal(p.id, value, value === "decline" && written ? written : undefined),
      ({ outcome, question: now }) => {
        const taken = outcome.outcome === "confirmed" || outcome.outcome === "declined";
        setCame({ outcome, question: now });
        if (taken) setNote("");
        onAnswered?.(now, taken);
      },
    );
  };
  return (
    <>
      <View style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.lg, rowGap: spacing.xs }}>
        <Value label={t("proposal.old")} testID={`proposal-old-${p.id}`} text={valueText(t, p.setting, p.old_value)} />
        <Value label={t("proposal.new")} testID={`proposal-new-${p.id}`} text={to} strong />
      </View>
      {p.above_limit ? <AppBanner tone="warning" testID={`proposal-above-${p.id}`} text={t("proposal.aboveLimit", { limit: valueText(t, p.setting, p.above_limit) })} /> : null}
      {p.replaces_value ? (
        <AppText role="caption" tone="muted" testID={`proposal-replaces-${p.id}`}>
          {t("proposal.replaces", { value: valueText(t, p.setting, p.replaces_value) })}
        </AppText>
      ) : null}
      <View>
        <AppText role="caption" tone="muted">
          {t("proposal.reason")}
        </AppText>
        <AppText testID={`proposal-reason-${p.id}`} numberOfLines={long && !whole ? REASON_LINES : undefined}>
          {p.reason}
        </AppText>
        {long ? <FoldToggle open={whole} label={t("proposal.reason.more")} onToggle={() => setWhole(!whole)} /> : null}
      </View>
      {p.user_asked ? <AppText testID={`proposal-asked-${p.id}`}>{t("proposal.userAsked")}</AppText> : null}
      {p.evidence.length > 0 ? (
        <View testID={`proposal-evidence-${p.id}`}>
          <AppText role="caption" tone="muted">
            {t("proposal.evidence")}
          </AppText>
          {p.evidence.map((e) => (
            <AppText key={e.id}>{evidenceText(t, e, formatSince(e.last_at * 1000, Math.max(now, e.last_at * 1000)), tasks?.find((x) => x.id === e.task)?.title)}</AppText>
          ))}
        </View>
      ) : null}
      {p.state === "open" ? (
        <AppText role="caption" tone="muted" testID={`proposal-affects-${p.id}`}>
          {affectsText(t, p)}
        </AppText>
      ) : null}
      {/* There before it has anything to say, so that a screen reader hears it. */}
      <View accessibilityLiveRegion="polite" style={said === undefined ? { position: "absolute" } : undefined}>
        {said === undefined ? null : <AppText testID={`proposal-outcome-${p.id}`}>{said}</AppText>}
      </View>
      {mayChange && p.state === "open" && question.status === "pending" ? (
        <>
          <AppTextField
            multiline
            label={t("proposal.note")}
            value={note}
            onChangeText={setNote}
            disabled={busy}
            testID={`proposal-note-${p.id}`}
            {...(tooLong ? { error: t("proposal.note.tooLong", { max: NOTE_MAX }) } : { helper: t(written ? "proposal.note.blocksConfirm" : "proposal.note.helper") })}
          />
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
            <AppButton label={t("proposal.decline")} accessibilityLabel={t("proposal.decline.of", { change })} disabled={busy || tooLong} loading={busy && asked === "decline"} testID={`proposal-decline-${p.id}`} onPress={() => answer("decline")} />
            <AppButton emphasis="tonal" label={t("proposal.confirm")} accessibilityLabel={t("proposal.confirm.of", { change })} disabled={busy || written !== ""} loading={busy && asked === "confirm"} testID={`proposal-confirm-${p.id}`} onPress={() => answer("confirm")} />
          </View>
        </>
      ) : null}
    </>
  );
}

function Value({ label, text, strong = false, testID }: { label: string; text: string; strong?: boolean; testID: string }) {
  return (
    <View style={{ flexShrink: 1 }}>
      <AppText role="caption" tone="muted">
        {label}
      </AppText>
      <AppText role={strong ? "bodyStrong" : "body"} testID={testID}>
        {text}
      </AppText>
    </View>
  );
}
