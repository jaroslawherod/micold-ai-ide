// The review tools of the Changes view (#2061 M5f1, plan.md *M5f design*): how many changed files
// are reviewed, the source's draft count with Send to session and Clear sent, the daemon's sending
// state, and why the last write was refused; plus the toggle that marks the selected file. The
// source is the working tree, or the pull request `review.pr` (#2061 M5f2).
import React from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { ReviewComment, ReviewEntry } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { Review } from "./useReview";

/** An entry's comments of one source: pull request `pr`, or the working tree when absent. */
export const commentsOf = (entry: ReviewEntry, pr: number | undefined): ReviewComment[] => entry.comments.filter((c) => c.pr === pr);

/** One source's reviewed files by path: true while the mark is current (or not known), false once the file changed since. */
export function marksOf(entry: ReviewEntry, pr: number | undefined): Map<string, boolean> {
  return new Map(entry.marks.filter((m) => m.pr === pr).map((m) => [m.path, m.current !== false]));
}

/** `files`: the listed changed files, and `total` every changed file; absent while the list is not read. */
export function ReviewBar({ review, files, total }: { review: Review; files?: readonly { path: string }[]; total?: number }) {
  const t = useT();
  const theme = useTheme();
  const muted = { color: theme.colors.onSurfaceVariant };
  const { state } = review;
  if (state.kind === "loading") return null;
  if (state.kind === "failed") {
    return (
      <Text testID="review-failed-read" accessibilityRole="alert" variant="bodySmall" style={muted}>
        {t("review.readFailed", { reason: t(state.reason) })}
      </Text>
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
          <Text testID="review-progress" variant="bodySmall" style={muted}>
            {t("review.marks.progress", { reviewed, total: total ?? files.length })}
          </Text>
        ) : null}
        <Text testID="review-drafts" variant="bodySmall" style={{ flex: 1, minWidth: 120 }}>
          {drafts === 0 ? t("review.send.noDrafts") : t("review.send.drafts", { count: drafts })}
        </Text>
        {sent ? (
          <Button mode="text" compact testID="review-clear-sent" disabled={review.busy} onPress={() => void review.clearSent()} accessibilityLabel={t("review.send.clearSentLabel")}>
            {t("review.send.clearSent")}
          </Button>
        ) : null}
        <Button
          mode="contained"
          compact
          testID="review-send"
          disabled={drafts === 0 || review.busy || state.entry.sending}
          onPress={() => void review.send()}
          accessibilityLabel={t("review.send.sendLabel")}
        >
          {t("review.send.send")}
        </Button>
      </View>
      {state.entry.sending ? (
        <Text testID="review-sending" accessibilityRole="text" variant="bodySmall" style={muted}>
          {t("review.send.sending")}
        </Text>
      ) : null}
      {review.error ? (
        <Text testID="review-error" accessibilityRole="alert" variant="bodySmall" style={{ color: theme.colors.error }}>
          {t(review.error)}
        </Text>
      ) : null}
    </View>
  );
}

/** Marks the selected file reviewed, or removes its mark; a mark the file changed since can be renewed or removed. */
export function MarkToggle({ review, path }: { review: Review; path: string }) {
  const t = useT();
  if (review.state.kind !== "ready") return null;
  const mark = marksOf(review.state.entry, review.pr).get(path);
  const unmark = (
    <Button mode="outlined" compact testID="review-unmark" disabled={review.busy} onPress={() => void review.setReviewed(path, false)} accessibilityLabel={t("review.marks.unmarkLabel", { path })}>
      {t("review.marks.unmark")}
    </Button>
  );
  if (mark === true) return <View style={{ flexDirection: "row" }}>{unmark}</View>;
  return (
    <View style={{ flexDirection: "row", gap: spacing.sm, flexWrap: "wrap" }}>
      <Button mode="outlined" compact testID="review-mark" disabled={review.busy} onPress={() => void review.setReviewed(path, true)} accessibilityLabel={t("review.marks.markLabel", { path })}>
        {t(mark === false ? "review.marks.markAgain" : "review.marks.mark")}
      </Button>
      {mark === false ? unmark : null}
    </View>
  );
}
