// Review comments on a diff's lines (#2061 M5f1): the button that starts one on a line, the editor,
// and a comment as shown under its line, with its status and reply; a draft can be edited and
// deleted. `DiffView` places them and holds the one open editor (`Editing`), so its text outlives a
// re-read that moves the line or the comment; the writes come from `useReview` through `CommentTools`.
import React from "react";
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

/** A line's text without a CRLF file's carriage return, as the daemon compares lines (`anchor::bare`). */
const bare = (text: string) => (text.endsWith("\r") ? text.slice(0, -1) : text);

/** Whether a comment is shown under `line`: its last line is that line on its side and still reads as
 *  quoted. Once the file moved under it, it is listed off the diff instead of under another line. */
export function endsOn(comment: ReviewComment, line: DiffLine): boolean {
  const at = comment.side === "old" ? line.kind !== "added" && line.old === comment.end : line.kind !== "removed" && line.new === comment.end;
  const quoted = comment.quote[comment.quote.length - 1];
  return at && (quoted === undefined || bare(quoted) === bare(line.text));
}

/** Whether two comment lines are the same line: side, number and text. */
export const sameLine = (a: CommentLine, b: CommentLine) => a.side === b.side && a.line === b.line && bare(a.text) === bare(b.text);

/** The one open comment editor: a new comment on the line `at` as it read when the editor opened,
 *  or an edit of a draft; `draft` is the text typed so far. */
export type Editing = { kind: "add"; at: CommentLine; draft: string } | { kind: "edit"; id: string; draft: string };

/** The open editor and its setter, held by `DiffView`. */
export interface EditorControl {
  editing?: Editing;
  set: React.Dispatch<React.SetStateAction<Editing | undefined>>;
}

/** Whether `editing` is the editor of `target` (a new comment's line, or a draft's id). */
export function isEditor(editing: Editing | undefined, target: CommentLine | string): boolean {
  if (!editing) return false;
  return typeof target === "string" ? editing.kind === "edit" && editing.id === target : editing.kind === "add" && sameLine(editing.at, target);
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

export function CommentEditor({ value, onChange, busy, onSave, onCancel }: { value: string; onChange: (text: string) => void; busy: boolean; onSave: () => void; onCancel: () => void }) {
  const t = useT();
  return (
    <View testID="comment-editor" style={{ gap: spacing.xs, paddingVertical: spacing.xs }}>
      <TextInput testID="comment-input" mode="outlined" dense multiline autoFocus label={t("review.comment.input")} accessibilityLabel={t("review.comment.input")} value={value} onChangeText={onChange} editable={!busy} />
      <View style={{ flexDirection: "row", gap: spacing.sm }}>
        <Button mode="contained" compact testID="comment-save" disabled={busy || value.trim() === ""} onPress={onSave}>
          {t("review.comment.save")}
        </Button>
        <Button mode="text" compact testID="comment-cancel" onPress={onCancel}>
          {t("review.comment.cancel")}
        </Button>
      </View>
    </View>
  );
}

/** The open editor of `target`, if it is open: typing, Save (closing it once saved, unless another
 *  editor was opened meanwhile) and Cancel. */
export function EditorFor({ target, control, busy, save }: { target: CommentLine | string; control: EditorControl; busy: boolean; save: (draft: string) => Promise<boolean> }) {
  const { editing, set } = control;
  if (!editing || !isEditor(editing, target)) return null;
  const mine = (now: Editing | undefined) => isEditor(now, target);
  return (
    <CommentEditor
      value={editing.draft}
      busy={busy}
      onChange={(draft) => set((now) => (now && mine(now) ? { ...now, draft } : now))}
      onCancel={() => set((now) => (mine(now) ? undefined : now))}
      onSave={() => {
        void save(editing.draft).then((ok) => ok && set((now) => (mine(now) ? undefined : now)));
      }}
    />
  );
}

export function CommentCard({ comment, tools, control }: { comment: ReviewComment; tools: CommentTools; control: EditorControl }) {
  const t = useT();
  const theme = useTheme();
  const at = t("review.comment.at", { side: comment.side, line: comment.end });
  const status = t(STATUS[comment.status]);
  // Only a draft is edited: once a re-read shows it sent, its card shows again.
  if (comment.status === "draft" && isEditor(control.editing, comment.id)) return <EditorFor target={comment.id} control={control} busy={tools.busy} save={(draft) => tools.onEdit(comment.id, draft)} />;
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
          <Button mode="text" compact testID="comment-edit" disabled={tools.busy} onPress={() => control.set({ kind: "edit", id: comment.id, draft: comment.text })} accessibilityLabel={t("review.comment.editLabel", { at })}>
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
