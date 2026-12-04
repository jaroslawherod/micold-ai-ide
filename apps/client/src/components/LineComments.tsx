// Review comments on a diff's lines (#2061 M5f1): the button that starts one on a line, the editor,
// and a comment as shown under its line, with its status and reply; a draft can be edited and
// deleted. `DiffView` places them; the writes come from `useReview` through `CommentTools`.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { Button, Text, TextInput, useTheme } from "react-native-paper";
import type { CommentStatus, DiffLine, ReviewComment, ReviewSide } from "@micold/protocol";
import type { MessageId } from "../i18n/catalog";
import { useT } from "../i18n/IntlProvider";
import { useFocusRing } from "../platform/focusRing";
import { spacing } from "../theme/tokens.generated";

/** One line of a diff a comment is written on: its side, its number on that side, its text. */
export interface CommentLine {
  side: ReviewSide;
  line: number;
  text: string;
}

/** What a diff needs to show and write one file's comments. */
export interface CommentTools {
  /** The file's comments, of the source the diff was read from. */
  comments: readonly ReviewComment[];
  /** A write runs: the buttons that write are off. */
  busy: boolean;
  onAdd: (at: CommentLine, text: string) => Promise<boolean>;
  onEdit: (id: string, text: string) => Promise<boolean>;
  onDelete: (id: string) => Promise<boolean>;
}

/** The line a comment is written on: a removed line by its old number, any other by its new one. */
export function commentLineOf(line: DiffLine): CommentLine | undefined {
  if (line.kind === "removed") return line.old === undefined ? undefined : { side: "old", line: line.old, text: line.text };
  return line.new === undefined ? undefined : { side: "new", line: line.new, text: line.text };
}

/** Whether a comment is shown under `line`: its last line is that line on its side and still reads as
 *  quoted. Once the file moved under it, it is listed off the diff instead of under another line. */
export function endsOn(comment: ReviewComment, line: DiffLine): boolean {
  const at = comment.side === "old" ? line.kind !== "added" && line.old === comment.end : line.kind !== "removed" && line.new === comment.end;
  const quoted = comment.quote[comment.quote.length - 1];
  return at && (quoted === undefined || quoted === line.text);
}

const STATUS = { draft: "review.comment.status.draft", sent: "review.comment.status.sent", applied: "review.comment.status.applied", answered: "review.comment.status.answered" } as const satisfies Record<CommentStatus, MessageId>;

export function AddCommentButton({ at, onPress }: { at: CommentLine; onPress: () => void }) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  return (
    <Pressable
      testID="diff-comment-line"
      accessibilityRole="button"
      accessibilityLabel={t("review.comment.addLabel", { side: at.side, line: at.line })}
      onPress={onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[{ width: 24, alignItems: "center", borderRadius: 4, flexShrink: 0 }, ring.style]}
    >
      <Text variant="labelSmall" style={{ color: theme.colors.primary }}>
        +
      </Text>
    </Pressable>
  );
}

export function CommentEditor({ initial = "", busy, onSave, onCancel }: { initial?: string; busy: boolean; onSave: (text: string) => void; onCancel: () => void }) {
  const t = useT();
  const [text, setText] = useState(initial);
  return (
    <View testID="comment-editor" style={{ gap: spacing.xs, paddingVertical: spacing.xs }}>
      <TextInput testID="comment-input" mode="outlined" dense multiline autoFocus label={t("review.comment.input")} accessibilityLabel={t("review.comment.input")} value={text} onChangeText={setText} />
      <View style={{ flexDirection: "row", gap: spacing.sm }}>
        <Button mode="contained" compact testID="comment-save" disabled={busy || text.trim() === ""} onPress={() => onSave(text)}>
          {t("review.comment.save")}
        </Button>
        <Button mode="text" compact testID="comment-cancel" onPress={onCancel}>
          {t("review.comment.cancel")}
        </Button>
      </View>
    </View>
  );
}

export function CommentCard({ comment, tools }: { comment: ReviewComment; tools: CommentTools }) {
  const t = useT();
  const theme = useTheme();
  const [editing, setEditing] = useState(false);
  const at = t("review.comment.at", { side: comment.side, line: comment.end });
  const status = t(STATUS[comment.status]);
  if (editing) {
    return (
      <CommentEditor
        initial={comment.text}
        busy={tools.busy}
        onCancel={() => setEditing(false)}
        onSave={(text) => {
          void tools.onEdit(comment.id, text).then((ok) => ok && setEditing(false));
        }}
      />
    );
  }
  return (
    <View
      testID="review-comment"
      style={{ gap: spacing.xs, padding: spacing.sm, marginVertical: spacing.xs, borderRadius: 8, borderWidth: 1, borderColor: theme.colors.outlineVariant, backgroundColor: theme.colors.surfaceVariant }}
    >
      {/* One element for a screen reader; the buttons below stay reachable on their own. */}
      <View accessible accessibilityLabel={t("review.comment.label", { status, at, text: comment.text })} style={{ gap: spacing.xs }}>
        <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {`${status} · ${at}`}
        </Text>
        <Text variant="bodySmall">{comment.text}</Text>
        {comment.reply ? (
          <Text testID="review-comment-reply" variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
            {t("review.comment.reply", { reply: comment.reply })}
          </Text>
        ) : null}
      </View>
      {comment.status === "draft" ? (
        <View style={{ flexDirection: "row", gap: spacing.sm }}>
          <Button mode="text" compact testID="comment-edit" disabled={tools.busy} onPress={() => setEditing(true)} accessibilityLabel={t("review.comment.editLabel", { at })}>
            {t("review.comment.edit")}
          </Button>
          <Button mode="text" compact testID="comment-delete" disabled={tools.busy} onPress={() => void tools.onDelete(comment.id)} accessibilityLabel={t("review.comment.deleteLabel", { at })}>
            {t("review.comment.delete")}
          </Button>
        </View>
      ) : null}
    </View>
  );
}
