// What waits for the user on one coordinator (#2989 FR-009): its questions, then its items overdue in
// review, each oldest first and counted; then the questions whose asker has stopped. An answered question
// leaves, except one this window tried to answer: it stays until its request is taken, so that a refusal
// says who answered first.
import React, { useMemo, useState } from "react";
import { View } from "react-native";
import type { QuestionRow, TaskRow } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppCard, AppText } from "../../../ui";
import { RelativeTime } from "../../../ui/RelativeTime";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { QuestionCard } from "../QuestionCard";
import { useItemText } from "../useItemText";
import { needsYouItems, workerTitle, type WaitingItem } from "./derive";
import { Section } from "./Section";

/** The question to bring into view; a new object for each request. */
export interface QuestionFocus {
  question: string;
}

export interface WaitingCards {
  /** The counted items, with the answered questions this window still holds. */
  items: WaitingItem[];
  gone: QuestionRow[];
  count: number;
  hold(question: string): void;
  release(question: string): void;
}

export function useWaitingCards(coordinator: string): WaitingCards {
  const snapshot = useSnapshot((s) => s.snapshot);
  const [held, setHeld] = useState<ReadonlySet<string>>(new Set());
  return useMemo(() => {
    const { items, gone, count } = needsYouItems(snapshot, coordinator);
    const kept = (snapshot?.questions ?? []).filter((q) => held.has(q.request_id) && q.status === "answered");
    const questions = [...items.flatMap((i) => (i.kind === "question" ? [i.question] : [])), ...kept].sort((a, b) => a.created_at - b.created_at);
    return {
      items: [...questions.map((question) => ({ kind: "question" as const, id: question.request_id, question })), ...items.filter((i) => i.kind === "overdue")],
      gone,
      count,
      hold: (id) => setHeld((h) => new Set([...h, id])),
      release: (id) => setHeld((h) => new Set([...h].filter((x) => x !== id))),
    };
  }, [snapshot, coordinator, held]);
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
  const asker = worker ? workerTitle(worker, snapshot?.tasks, snapshot?.projects) : q.asker_unit ? (snapshot?.tasks?.find((x) => x.unit === q.asker_unit)?.title ?? q.asker_unit) : t("desk.asker.coordinator");
  return (
    <QuestionCard question={q} asker={asker} focus={focus?.question === q.request_id ? focus : undefined} onTry={() => cards.hold(q.request_id)} onTaken={() => cards.release(q.request_id)} />
  );
}

export function NeedsYou({ coordinator, focus, onOpenBoard }: { coordinator: string; focus?: QuestionFocus; onOpenBoard(): void }) {
  const t = useT();
  const cards = useWaitingCards(coordinator);
  return (
    <Section title={t("coordinator.page.needsYou")} count={cards.count} countTestID="needs-you-count" testID="coordinator-needs-you">
      {cards.items.length + cards.gone.length === 0 ? (
        <AppText tone="muted" testID="needs-you-empty">
          {t("coordinator.page.needsYouEmpty")}
        </AppText>
      ) : null}
      {cards.items.map((item) => (
        <WaitingCard key={item.id} item={item} cards={cards} focus={focus} onOpenBoard={onOpenBoard} />
      ))}
      {cards.gone.map((q) => (
        <Question key={q.request_id} question={q} cards={cards} focus={focus} />
      ))}
    </Section>
  );
}

/** An item that waits in review longer than its project allows (#2814 FR-046). It is decided on the Board. */
function OverdueCard({ task, onOpenBoard }: { task: TaskRow; onOpenBoard(): void }) {
  const t = useT();
  const { wait, error } = useItemText()(task);
  return (
    <View testID={`needs-you-review-${task.id}`} role="group" accessibilityLabel={task.title}>
      <AppCard padding="sm" tone="outlined">
        <View style={{ gap: spacing.sm, alignItems: "flex-start" }}>
          <AppText role="bodyStrong">{task.title}</AppText>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
            <AppText role="caption" tone="muted">
              {t("needsYou.review.since")}
            </AppText>
            <RelativeTime at={task.phase_since * 1000} />
          </View>
          {wait ? <AppText>{wait}</AppText> : null}
          {error ? (
            <AppText role="caption" tone="danger">
              {error}
            </AppText>
          ) : null}
          <AppButton emphasis="tonal" label={t("desk.overdue.board")} accessibilityLabel={t("desk.overdue.boardOf", { title: task.title })} testID={`needs-you-board-${task.id}`} onPress={onOpenBoard} />
        </View>
      </AppCard>
    </View>
  );
}
