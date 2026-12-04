// The review drawer of the Changes view (#2061 M5f3, plan.md *M5f design*): every comment of the
// location across files and sources, grouped by source and file. Open takes the user to the comment's
// file and line; a sent comment can be marked applied or answered by hand, and a source's drafts can
// be discarded together (after a second press). It is a panel in the page, not a modal, so the diff
// beside it stays usable.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput, useTheme } from "react-native-paper";
import type { CommentStatus, ReviewComment } from "@micold/protocol";
import { commentAt } from "../../components/LineComments";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import type { Review } from "./useReview";

const STATUS = { draft: "review.comment.status.draft", sent: "review.comment.status.sent", applied: "review.comment.status.applied", answered: "review.comment.status.answered" } as const satisfies Record<CommentStatus, MessageId>;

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
  const theme = useTheme();
  const [noting, setNoting] = useState<string | undefined>(undefined);
  const at = commentAt(t, comment);
  return (
    <View testID="drawer-comment" style={{ gap: spacing.xs, paddingVertical: spacing.xs }}>
      <View accessible accessibilityLabel={t("review.comment.label", { status: t(STATUS[comment.status]), at, text: comment.text })} style={{ gap: 2 }}>
        <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {`${t(STATUS[comment.status])} · ${at}`}
        </Text>
        <Text variant="bodySmall">{comment.text}</Text>
        {comment.reply ? (
          <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
            {t("review.comment.reply", { reply: comment.reply })}
          </Text>
        ) : null}
      </View>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
        <Button mode="text" compact testID="drawer-open" disabled={!reachable} onPress={onOpen} accessibilityLabel={t("review.drawer.openLabel", { path: comment.path, at })}>
          {t("review.drawer.open")}
        </Button>
        {comment.status === "sent" ? (
          <>
            <Button mode="text" compact testID="drawer-applied" disabled={review.busy} onPress={() => void review.mark(comment.id, "applied", "")} accessibilityLabel={t("review.drawer.appliedLabel", { path: comment.path, at })}>
              {t("review.drawer.applied")}
            </Button>
            <Button mode="text" compact testID="drawer-answered" disabled={review.busy} onPress={() => setNoting(noting === undefined ? "" : undefined)} accessibilityLabel={t("review.drawer.answeredLabel", { path: comment.path, at })}>
              {t("review.drawer.answered")}
            </Button>
          </>
        ) : null}
      </View>
      {noting !== undefined ? (
        <View testID="drawer-note" style={{ gap: spacing.xs }}>
          <TextInput testID="drawer-note-input" mode="outlined" dense multiline autoFocus label={t("review.drawer.note")} accessibilityLabel={t("review.drawer.note")} value={noting} onChangeText={setNoting} editable={!review.busy} />
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <Button
              mode="contained"
              compact
              testID="drawer-note-save"
              disabled={review.busy || noting.trim() === ""}
              onPress={() => void review.mark(comment.id, "answered", noting).then((ok) => ok && setNoting(undefined))}
            >
              {t("review.drawer.noteSave")}
            </Button>
            <Button mode="text" compact testID="drawer-note-cancel" onPress={() => setNoting(undefined)}>
              {t("review.comment.cancel")}
            </Button>
          </View>
        </View>
      ) : null}
    </View>
  );
}

function Source({ pr, comments, review, reachable, onOpen }: { pr: number | undefined; comments: readonly ReviewComment[]; review: Review; reachable: boolean; onOpen: (c: ReviewComment) => void }) {
  const t = useT();
  const theme = useTheme();
  const [confirm, setConfirm] = useState(false);
  const drafts = comments.filter((c) => c.status === "draft").length;
  const paths = [...new Set(comments.map((c) => c.path))].sort();
  return (
    <View testID="drawer-source" style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <Text variant="titleSmall" style={{ flex: 1, minWidth: 120 }}>
          {pr === undefined ? t("changes.source.workingTree") : t("changes.source.pr", { number: pr })}
        </Text>
        {drafts > 0 && !confirm ? (
          <Button mode="text" compact testID="drawer-discard" disabled={review.busy} onPress={() => setConfirm(true)} accessibilityLabel={t("review.drawer.discardLabel", { count: drafts })}>
            {t("review.drawer.discard")}
          </Button>
        ) : null}
      </View>
      {confirm ? (
        <View testID="drawer-discard-confirm" accessibilityRole="alert" style={{ gap: spacing.xs }}>
          <Text variant="bodySmall">{t("review.drawer.discardAsk", { count: drafts })}</Text>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <Button mode="contained" compact testID="drawer-discard-yes" disabled={review.busy} onPress={() => void review.discardPending(pr).then(() => setConfirm(false))}>
              {t("review.drawer.discardYes")}
            </Button>
            <Button mode="text" compact testID="drawer-discard-no" onPress={() => setConfirm(false)}>
              {t("review.comment.cancel")}
            </Button>
          </View>
        </View>
      ) : null}
      {!reachable ? (
        <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {t("review.drawer.unreachable")}
        </Text>
      ) : null}
      {paths.map((path) => (
        <View key={path} style={{ gap: 0 }}>
          <Text testID="drawer-path" variant="labelMedium" style={{ fontFamily: "monospace" }}>
            {path}
          </Text>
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
  const theme = useTheme();
  return (
    <View testID="review-drawer" accessibilityLabel={t("review.drawer.label")} style={{ gap: spacing.sm, padding: spacing.md, borderRadius: 8, borderWidth: 1, borderColor: theme.colors.outlineVariant }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="titleSmall" accessibilityRole="header" style={{ flex: 1 }}>
          {t("review.drawer.title", { count: comments.length })}
        </Text>
        <Button mode="text" compact testID="drawer-close" onPress={onClose} accessibilityLabel={t("review.drawer.closeLabel")}>
          {t("review.drawer.close")}
        </Button>
      </View>
      {missing ? (
        <Text testID="drawer-missing" accessibilityRole="alert" variant="bodySmall">
          {t("review.drawer.missing", { path: missing })}
        </Text>
      ) : null}
      {comments.length === 0 ? <Text variant="bodySmall">{t("review.drawer.empty")}</Text> : null}
      {sourcesOf(comments).map((pr) => (
        <Source key={pr ?? "tree"} pr={pr} comments={comments.filter((c) => c.pr === pr)} review={review} reachable={reachable(pr)} onOpen={onOpen} />
      ))}
    </View>
  );
}
