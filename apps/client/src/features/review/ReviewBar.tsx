// The review tools of the Changes view (#2061 M5f1, plan.md *M5f design*): how many changed files
// are reviewed, the source's draft count with Send to session and Clear sent, the daemon's sending
// state, and why the last write was refused; plus the toggle that marks the selected file. The
// source is the working tree, or the pull request `review.pr` (#2061 M5f2).
import React from "react";
import { View } from "react-native";
import type { ReviewComment, ReviewEntry } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppButton, AppText } from "../../ui";
import type { Review } from "./useReview";

/** An entry's comments of one source: pull request `pr`, or the working tree when absent. */
export const commentsOf = (entry: ReviewEntry, pr: number | undefined): ReviewComment[] => entry.comments.filter((c) => c.pr === pr);

/** One source's reviewed files by path: true while the mark is current (or not known), false once the file changed since. */
export function marksOf(entry: ReviewEntry, pr: number | undefined): Map<string, boolean> {
  return new Map(entry.marks.filter((m) => m.pr === pr).map((m) => [m.path, m.current !== false]));
}

/** `files`: the listed changed files, and `total` every changed file; absent while the list is not read. */
export function ReviewBar({ review, files, total, noSend = false }: { review: Review; files?: readonly { path: string }[]; total?: number; noSend?: boolean }) {
  // `noSend`: a task's review sends through its own bar (#3178).
  const t = useT();
  const { state } = review;
  if (state.kind === "loading") return null;
  if (state.kind === "failed") {
    return (
      <AppText testID="review-failed-read" accessibilityRole="alert" role="caption" tone="muted">
        {t("review.readFailed", { reason: t(state.reason) })}
      </AppText>
    );
  }
  const comments = commentsOf(state.entry, review.pr);
  const drafts = comments.filter((c) => c.status === "draft").length;
  const sent = comments.some((c) => c.status !== "draft");
  const marks = marksOf(state.entry, review.pr);
  // Files past the listed ones can be marked too (by another client): count every current mark, up to
  // the number of changed files.
  const listed = files?.filter((f) => marks.get(f.path) === true).length ?? 0;
  const reviewed = total !== undefined && files && total > files.length ? Math.min(total, [...marks.values()].filter(Boolean).length) : listed;
  return (
    <View testID="review-bar" style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        {files ? (
          <AppText testID="review-progress" role="caption" tone="muted">
            {t("review.marks.progress", { reviewed, total: total ?? files.length })}
          </AppText>
        ) : null}
        <View style={{ flex: 1, minWidth: 120 }}>
          <AppText testID="review-drafts" role="caption">
            {drafts === 0 ? t("review.send.noDrafts") : t("review.send.drafts", { count: drafts })}
          </AppText>
        </View>
        {sent ? <AppButton testID="review-clear-sent" label={t("review.send.clearSent")} disabled={review.busy} onPress={() => void review.clearSent()} accessibilityLabel={t("review.send.clearSentLabel")} /> : null}
        {noSend ? null : <AppButton emphasis="primary" testID="review-send" label={t("review.send.send")} disabled={drafts === 0 || review.busy || state.entry.sending} onPress={() => void review.send()} accessibilityLabel={t("review.send.sendLabel")} />}
      </View>
      {state.entry.sending ? (
        <AppText testID="review-sending" accessibilityRole="text" role="caption" tone="muted">
          {t("review.send.sending")}
        </AppText>
      ) : null}
      {review.error ? (
        <AppText testID="review-error" accessibilityRole="alert" role="caption" tone="danger">
          {t(review.error)}
        </AppText>
      ) : null}
    </View>
  );
}

/** Marks the selected file reviewed, or removes its mark; a mark the file changed since can be renewed or removed. */
export function MarkToggle({ review, path }: { review: Review; path: string }) {
  const t = useT();
  if (review.state.kind !== "ready") return null;
  const mark = marksOf(review.state.entry, review.pr).get(path);
  const unmark = <AppButton emphasis="tonal" testID="review-unmark" label={t("review.marks.unmark")} disabled={review.busy} onPress={() => void review.setReviewed(path, false)} accessibilityLabel={t("review.marks.unmarkLabel", { path })} />;
  if (mark === true) return <View style={{ flexDirection: "row" }}>{unmark}</View>;
  return (
    <View style={{ flexDirection: "row", gap: spacing.sm, flexWrap: "wrap" }}>
      <AppButton emphasis="tonal" testID="review-mark" label={t(mark === false ? "review.marks.markAgain" : "review.marks.mark")} disabled={review.busy} onPress={() => void review.setReviewed(path, true)} accessibilityLabel={t("review.marks.markLabel", { path })} />
      {mark === false ? unmark : null}
    </View>
  );
}
