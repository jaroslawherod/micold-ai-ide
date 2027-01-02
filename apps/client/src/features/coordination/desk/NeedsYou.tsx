// What waits for the user on one coordinator (#2989 FR-009): its questions, then its items overdue in
// review, each oldest first and counted; then the questions whose asker has stopped. An answered question
// leaves, except one this window tried to answer: it stays behind the counted ones, so that a refusal says who
// answered first, until its request is taken or the user lets it go.
import React, { useMemo } from "react";
import { View } from "react-native";
import type { ChildRow, QuestionRow, TaskRow } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useDraft } from "../../../platform/drafts";
import { useApi } from "../../../platform/api/ApiProvider";
import { useCallerRole } from "../../../platform/api/useMayChange";
import { useRequest } from "../../../platform/api/useRequest";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppCard, AppText } from "../../../ui";
import { RelativeTime } from "../../../ui/RelativeTime";
import { AllowNotifications } from "../../sessions/attention/AllowNotifications";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { mayWithdraw, mergesUnapproved } from "../board";
import { QuestionCard } from "../QuestionCard";
import { useItemText } from "../useItemText";
import { needsYouItems, workerTitle, type WaitingItem } from "./derive";
import { Section } from "./Section";
import { WorkerRow } from "./WorkerRow";

/** The question to bring into view; a new object for each request. */
export interface QuestionFocus {
  question: string;
  /** Said once the keyboard is on the card, so that a card that comes back does not take it again. */
  used?(): void;
}

export interface WaitingCards {
  /** The counted items. */
  items: WaitingItem[];
  /** The answered questions this window still holds; not counted. */
  kept: WaitingItem[];
  gone: QuestionRow[];
  workers: ChildRow[];
  count: number;
  /** Keeps a question that is no longer waiting; `now`: as the answer to it has it. */
  hold(now: QuestionRow): void;
  release(question: string): void;
}

const NONE: ReadonlyMap<string, QuestionRow> = new Map();

/** A held question as the feed has it now. */
const latest = (held: QuestionRow, now: QuestionRow | undefined): QuestionRow =>
  held.go_ahead ? { ...(now ?? { ...held, status: "dismissed" }), go_ahead: now?.go_ahead ?? held.go_ahead } : (now ?? held);

export function useWaitingCards(coordinator: string): WaitingCards {
  const snapshot = useSnapshot((s) => s.snapshot);
  // Outside the component: a held card outlives a hidden column, the Board and a view (3069).
  const [held, setHeld] = useDraft(`held:${coordinator}`, NONE);
  return useMemo(() => {
    const { items, workers, gone, count } = needsYouItems(snapshot, coordinator);
    // A proposal can be over without an answer (#2996), and then leave the feed: what the user pressed on stays.
    // So can a question for the go-ahead (#3072), whose row then no longer says what it was about.
    const over = (q: QuestionRow) => q.status === "answered" || (!!(q.proposal || q.go_ahead) && q.status === "dismissed");
    const now = (id: string) => snapshot?.questions?.find((q) => q.request_id === id);
    const kept = [...held.values()].map((q) => latest(q, now(q.request_id))).filter((q) => over(q) || (!!q.proposal && !now(q.request_id)));
    return {
      items,
      kept: kept.map((question) => ({ kind: "question" as const, id: question.request_id, question })),
      gone,
      workers,
      count,
      hold: (q) => setHeld((h) => new Map([...h, [q.request_id, q]])),
      release: (id) =>
        setHeld((h) => {
          if (!h.has(id)) return h;
          const rest = new Map([...h].filter(([x]) => x !== id));
          return rest.size === 0 ? NONE : rest;
        }),
    };
  }, [snapshot, coordinator, held, setHeld]);
}

interface CardProps {
  cards: WaitingCards;
  focus?: QuestionFocus;
  onOpenBoard(): void;
}

export function WaitingCard({ item, cards, focus, onOpenBoard }: CardProps & { item: WaitingItem }) {
  return item.kind === "overdue" ? <OverdueCard task={item.task} onOpenBoard={onOpenBoard} /> : <Question question={item.question} cards={cards} focus={focus} />;
}

function Question({ question: q, cards, focus }: { question: QuestionRow; cards: WaitingCards; focus?: QuestionFocus }) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const worker = q.asker_unit ? snapshot?.children?.find((c) => c.unit === q.asker_unit) : undefined;
  const asker = worker ? workerTitle(worker, snapshot?.tasks, snapshot?.projects) : q.asker_unit ? (snapshot?.tasks?.find((x) => x.unit === q.asker_unit)?.title ?? q.asker_unit) : q.proposal
      ? t("proposal.from", { name: snapshot?.coordinators?.find((c) => c.id === q.coordinator)?.name ?? "" })
      : t("desk.asker.coordinator");
  return (
    <QuestionCard question={q} asker={asker} focus={focus?.question === q.request_id ? focus : undefined} onTry={() => cards.hold(q)} onLate={cards.hold} onTaken={() => cards.release(q.request_id)} onSeen={() => cards.release(q.request_id)} />
  );
}

export function NeedsYou({ coordinator, focus, onOpenBoard, onOpenWorker }: { coordinator: string; focus?: QuestionFocus; onOpenBoard(): void; onOpenWorker(unit: string): void }) {
  const t = useT();
  const cards = useWaitingCards(coordinator);
  return (
    <Section title={t("coordinator.page.needsYou")} count={cards.count} countTestID="needs-you-count" testID="coordinator-needs-you">
      {cards.items.length + cards.kept.length + cards.gone.length + cards.workers.length === 0 ? (
        <AppText tone="muted" testID="needs-you-empty">
          {t("coordinator.page.needsYouEmpty")}
        </AppText>
      ) : null}
      {/* One list, so that a card keeps its refusal when it moves behind the counted ones. */}
      {[...cards.items, ...cards.kept].map((item) => (
        <WaitingCard key={item.id} item={item} cards={cards} focus={focus} onOpenBoard={onOpenBoard} />
      ))}
      {cards.gone.map((q) => (
        <Question key={q.request_id} question={q} cards={cards} focus={focus} />
      ))}
      {cards.workers.map((w) => (
        <WorkerRow key={w.unit} worker={w} onOpen={() => onOpenWorker(w.unit)} />
      ))}
      <AllowNotifications />
    </Section>
  );
}

/** An item that waits in review longer than its project allows (#2814 FR-046). It is decided on the Board. */
function OverdueCard({ task, onOpenBoard }: { task: TaskRow; onOpenBoard(): void }) {
  const t = useT();
  const { wait, decision, error } = useItemText()(task);
  const { orchestrator } = useApi();
  const isOwner = useCallerRole() === "owner";
  const board = useSnapshot((s) => s.snapshot?.projectBoards?.find((b) => b.project === task.project));
  const { busy, failure, run } = useRequest();
  return (
    <View testID={`needs-you-review-${task.id}`} role="group" accessibilityLabel={task.title}>
      <AppCard padding="sm">
        <View style={{ gap: spacing.sm, alignItems: "flex-start" }}>
          <AppText role="bodyStrong">{task.title}</AppText>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
            <AppText role="caption" tone="muted">
              {t("needsYou.review.since")}
            </AppText>
            <RelativeTime at={task.phase_since * 1000} />
          </View>
          {decision ? <AppText role="caption" tone="muted">{decision}</AppText> : null}
          {wait ? <AppText>{wait}</AppText> : null}
          {error ? (
            <AppText role="caption" tone="danger">
              {error}
            </AppText>
          ) : null}
          {failure ? (
            <AppText accessibilityRole="alert" role="caption" tone="danger" testID={`needs-you-failure-${task.id}`}>
              {t(failure)}
            </AppText>
          ) : null}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
            {isOwner && !mergesUnapproved(board, task) && mayWithdraw(task) ? (
              <AppButton emphasis="text" loading={busy} label={t("board.withdraw.short")} accessibilityLabel={t("board.withdraw.of", { title: task.title })} testID={`needs-you-withdraw-${task.id}`} onPress={() => run(() => orchestrator.withdrawApproval(task.id), () => {})} />
            ) : null}
            <AppButton emphasis="tonal" label={t("desk.overdue.board")} accessibilityLabel={t("desk.overdue.boardOf", { title: task.title })} testID={`needs-you-board-${task.id}`} onPress={onOpenBoard} />
          </View>
        </View>
      </AppCard>
    </View>
  );
}
