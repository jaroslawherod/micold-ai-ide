// The review drawer of the Changes view (#2061 M5f3, plan.md *M5f design*): every comment of the
// location across files and sources, grouped by source and file. Open takes the user to the comment's
// file and line; a sent comment can be marked applied or answered by hand, and a source's drafts can
// be discarded together (after a second press). It is a panel in the page, not a modal, so the diff
// beside it stays usable.
import React, { useState } from "react";
import { View } from "react-native";
import type { ReviewComment } from "@micold/protocol";
import { STATUS, commentAt } from "./LineComments";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppButton, AppCard, AppText, AppTextField } from "../../ui";
import type { Review } from "./useReview";

/** The sources a list of comments is on, the working tree (absent) first, then the pull requests by number. */
export function sourcesOf(comments: readonly ReviewComment[]): (number | undefined)[] {
  const prs = [...new Set(comments.flatMap((c) => (c.pr === undefined ? [] : [c.pr])))].sort((a, b) => a - b);
  return [...(comments.some((c) => c.pr === undefined) ? [undefined] : []), ...prs];
}

export interface ReviewDrawerProps {
  comments: readonly ReviewComment[];
  review: Review;
  /** Whether a source's files can be shown now: the working tree, or the location's own pull request. */
  reachable: (pr: number | undefined) => boolean;
  onOpen: (comment: ReviewComment) => void;
  onClose: () => void;
  /** The path of an opened comment whose file is no longer among the changed files. */
  missing?: string;
}

function Row({ comment, review, reachable, onOpen }: { comment: ReviewComment; review: Review; reachable: boolean; onOpen: () => void }) {
  const t = useT();
  const [noting, setNoting] = useState<string | undefined>(undefined);
  const at = commentAt(t, comment);
  return (
    <View testID="drawer-comment" style={{ gap: spacing.xs, paddingVertical: spacing.xs }}>
      <View accessible accessibilityLabel={t("review.comment.label", { status: t(STATUS[comment.status]), at, text: comment.text })} style={{ gap: spacing.xs }}>
        <AppText role="caption" tone="muted">
          {`${t(STATUS[comment.status])} · ${at}`}
        </AppText>
        <AppText>{comment.text}</AppText>
        {comment.reply ? (
          <AppText role="caption" tone="muted">
            {t("review.comment.reply", { reply: comment.reply })}
          </AppText>
        ) : null}
      </View>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
        <AppButton testID="drawer-open" label={t("review.drawer.open")} disabled={!reachable} onPress={onOpen} accessibilityLabel={t("review.drawer.openLabel", { path: comment.path, at })} />
        {comment.status === "sent" ? (
          <>
            <AppButton testID="drawer-applied" label={t("review.drawer.applied")} disabled={review.busy} onPress={() => void review.mark(comment.id, "applied", "")} accessibilityLabel={t("review.drawer.appliedLabel", { path: comment.path, at })} />
            <AppButton testID="drawer-answered" label={t("review.drawer.answered")} disabled={review.busy} onPress={() => setNoting(noting === undefined ? "" : undefined)} expanded={noting !== undefined} accessibilityLabel={t("review.drawer.answeredLabel", { path: comment.path, at })} />
          </>
        ) : null}
      </View>
      {noting !== undefined && comment.status === "sent" ? (
        <View testID="drawer-note" style={{ gap: spacing.xs }}>
          <AppTextField testID="drawer-note-input" multiline autoFocus label={t("review.drawer.note")} value={noting} onChangeText={setNoting} disabled={review.busy} />
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <AppButton emphasis="tonal" testID="drawer-note-save" label={t("review.drawer.noteSave")} disabled={review.busy || noting.trim() === ""} onPress={() => void review.mark(comment.id, "answered", noting).then((ok) => ok && setNoting(undefined))} />
            <AppButton testID="drawer-note-cancel" label={t("review.comment.cancel")} onPress={() => setNoting(undefined)} />
          </View>
        </View>
      ) : null}
    </View>
  );
}

function Source({ pr, comments, review, reachable, onOpen }: { pr: number | undefined; comments: readonly ReviewComment[]; review: Review; reachable: boolean; onOpen: (c: ReviewComment) => void }) {
  const t = useT();
  const [confirm, setConfirm] = useState(false);
  const drafts = comments.filter((c) => c.status === "draft").length;
  const paths = [...new Set(comments.map((c) => c.path))].sort();
  return (
    <View testID="drawer-source" style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <View style={{ flex: 1, minWidth: 120 }}>
          <AppText role="bodyStrong">{pr === undefined ? t("changes.source.workingTree") : t("changes.source.pr", { number: pr })}</AppText>
        </View>
        {drafts > 0 && !confirm ? <AppButton testID="drawer-discard" label={t("review.drawer.discard")} disabled={review.busy} onPress={() => setConfirm(true)} accessibilityLabel={t("review.drawer.discardLabel", { count: drafts })} /> : null}
      </View>
      {confirm ? (
        <View testID="drawer-discard-confirm" accessibilityRole="alert" style={{ gap: spacing.xs }}>
          <AppText>{t("review.drawer.discardAsk", { count: drafts })}</AppText>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <AppButton emphasis="destructive" testID="drawer-discard-yes" label={t("review.drawer.discardYes")} disabled={review.busy} onPress={() => void review.discardPending(pr).then((ok) => ok && setConfirm(false))} />
            <AppButton testID="drawer-discard-no" label={t("review.comment.cancel")} onPress={() => setConfirm(false)} />
          </View>
        </View>
      ) : null}
      {!reachable ? (
        <AppText role="caption" tone="muted">
          {t("review.drawer.unreachable")}
        </AppText>
      ) : null}
      {paths.map((path) => (
        <View key={path}>
          <AppText testID="drawer-path" role="code">
            {path}
          </AppText>
          {comments
            .filter((c) => c.path === path)
            .sort((a, b) => a.end - b.end)
            .map((c) => (
              <Row key={c.id} comment={c} review={review} reachable={reachable} onOpen={() => onOpen(c)} />
            ))}
        </View>
      ))}
    </View>
  );
}

export function ReviewDrawer({ comments, review, reachable, onOpen, onClose, missing }: ReviewDrawerProps) {
  const t = useT();
  return (
    <AppCard testID="review-drawer" label={t("review.drawer.label")} gap="sm">
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1 }}>
          <AppText role="bodyStrong" accessibilityRole="header">
            {t("review.drawer.title", { count: comments.length })}
          </AppText>
        </View>
        <AppButton testID="drawer-close" label={t("review.drawer.close")} onPress={onClose} accessibilityLabel={t("review.drawer.closeLabel")} />
      </View>
      {review.error ? (
        <AppText testID="drawer-error" accessibilityRole="alert" role="caption" tone="danger">
          {t(review.error)}
        </AppText>
      ) : null}
      {missing ? (
        <AppText testID="drawer-missing" accessibilityRole="alert" role="caption">
          {t("review.drawer.missing", { path: missing })}
        </AppText>
      ) : null}
      {comments.length === 0 ? <AppText>{t("review.drawer.empty")}</AppText> : null}
      {sourcesOf(comments).map((pr) => (
        <Source key={pr ?? "tree"} pr={pr} comments={comments.filter((c) => c.pr === pr)} review={review} reachable={reachable(pr)} onOpen={onOpen} />
      ))}
    </AppCard>
  );
}
