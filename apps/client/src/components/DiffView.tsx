// One file's unified diff (#2098, FR-007): hunks with old and new line numbers, added and removed
// lines marked by a sign as well as a tint, a note for what has no text to show, and a "show anyway"
// action for a diff over the size limits. Long lines wrap. With `comments` (#2061 M5f1) each line can
// take a review comment, and the file's comments show under the line they end on; one whose line is
// not in the diff is listed above the hunks, so none is hidden.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { FileDiff, Hunk } from "@micold/protocol";
import { assertNever } from "@micold/protocol";
import type { MessageId } from "../i18n/catalog";
import { useT } from "../i18n/IntlProvider";
import { spacing } from "../theme/tokens.generated";
import { AddCommentButton, CommentCard, EditorFor, commentLineOf, endsOn, extendTo, sameLine, type CommentLine, type CommentTools, type Editing, type EditorControl } from "./LineComments";

const SIGN = { context: " ", added: "+", removed: "-" } as const;

/** The editor a press on the comment button of `at` opens: a new comment there, or with Shift the open one widened to it. */
function openAt(lines: Hunk["lines"], editing: Editing | undefined, at: CommentLine, shift: boolean): Editing {
  const widened = shift && editing?.kind === "add" ? extendTo(lines, editing.at, at) : undefined;
  return widened && editing?.kind === "add" ? { kind: "add", at: widened, draft: editing.draft } : { kind: "add", at, draft: "" };
}

/** The line a save writes on: the open editor's (a range read again from the hunk as it is now, so a
 *  line a Refresh changed is quoted as it reads, and a range no longer in the hunk falls back to its last line), else `at`. */
function savedAt(lines: Hunk["lines"], editing: Editing | undefined, at: CommentLine): CommentLine {
  if (editing?.kind !== "add" || !sameLine(editing.at, at)) return at;
  const range = editing.at.range;
  return range ? (extendTo(lines, { ...at, line: range.start }, at) ?? at) : editing.at;
}

function HunkView({ hunk, tools, control }: { hunk: Hunk; tools?: CommentTools; control: EditorControl }) {
  const t = useT();
  const theme = useTheme();
  const tint = { context: undefined, added: theme.colors.tertiaryContainer, removed: theme.colors.errorContainer } as const;
  const header = `@@ -${hunk.oldStart},${hunk.oldLen} +${hunk.newStart},${hunk.newLen} @@${hunk.section ? ` ${hunk.section}` : ""}`;
  const last = hunk.lines.length - 1;
  return (
    <View testID="diff-hunk" accessibilityLabel={t("changes.diff.hunk", { header })} style={{ gap: 0 }}>
      <Text testID="diff-hunk-header" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, paddingVertical: spacing.xs }}>
        {header}
      </Text>
      {hunk.lines.map((line, i) => {
        const noNewline = i === last && (line.kind === "removed" ? hunk.oldNoNewline : line.kind === "added" ? hunk.newNoNewline : hunk.oldNoNewline || hunk.newNoNewline);
        const at = tools ? commentLineOf(line) : undefined;
        return (
          <View key={i}>
            <View testID={`diff-line-${line.kind}`} style={{ flexDirection: "row", gap: spacing.sm, backgroundColor: tint[line.kind] }}>
              {tools ? at ? <AddCommentButton at={at} onPress={(shift) => control.set(openAt(hunk.lines, control.editing, at, shift))} /> : <View style={{ width: 24 }} /> : null}
              <Text testID="diff-old" variant="labelSmall" style={{ width: 48, textAlign: "end", color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
                {line.old ?? ""}
              </Text>
              <Text testID="diff-new" variant="labelSmall" style={{ width: 48, textAlign: "end", color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
                {line.new ?? ""}
              </Text>
              <Text
                variant="bodySmall"
                accessibilityLabel={line.kind === "context" ? undefined : `${t(`changes.diff.${line.kind}`)}: ${line.text}`}
                style={{ flex: 1, minWidth: 0, fontFamily: "monospace", flexWrap: "wrap" }}
              >
                {`${SIGN[line.kind]} ${line.text}`}
              </Text>
            </View>
            {noNewline ? (
              <Text testID="diff-no-newline" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, paddingStart: 48 * 2 + spacing.sm * 2 }}>
                {t("changes.diff.noNewline")}
              </Text>
            ) : null}
            {tools ? tools.comments.filter((c) => endsOn(c, line)).map((c) => <CommentCard key={c.id} comment={c} tools={tools} control={control} />) : null}
            {tools && at ? <EditorFor target={at} control={control} busy={tools.busy} save={(draft) => tools.onAdd(savedAt(hunk.lines, control.editing, at), draft)} /> : null}
          </View>
        );
      })}
    </View>
  );
}

export interface DiffViewProps {
  diff: FileDiff;
  /** Asks for a `too_large` diff anyway. */
  onShowAnyway?: () => void;
  /** The file's review comments and their writes; without it the diff takes no comments. */
  comments?: CommentTools;
  /** The open comment editor, when the caller keeps it across the diff being read again; else the view keeps its own. */
  editor?: EditorControl;
}

function Note({ id, values }: { id: MessageId; values?: Record<string, number> }) {
  const t = useT();
  return (
    <Text testID="diff-note" variant="bodyMedium">
      {t(id, values)}
    </Text>
  );
}

/** The lines of `diff` a comment can be under. */
const linesOf = (diff: FileDiff) => (diff.kind === "text" ? diff.hunks.flatMap((h) => h.lines) : []);

export function DiffView({ diff, onShowAnyway, comments, editor }: DiffViewProps) {
  const t = useT();
  const theme = useTheme();
  const [own, setOwn] = useState<Editing | undefined>(undefined);
  const control: EditorControl = editor ?? { editing: own, set: setOwn };
  const { editing } = control;
  const lines = linesOf(diff);
  const off = comments ? comments.comments.filter((c) => !lines.some((l) => endsOn(c, l))) : [];
  // A new comment's editor whose line a re-read moved or removed stays open here, with its text; it
  // saves on the line as it read when the editor opened.
  const lost = editing?.kind === "add" && !lines.some((l) => {
    const at = commentLineOf(l);
    return at !== undefined && sameLine(at, editing.at);
  }) ? editing.at : undefined;
  return (
    <View style={{ gap: spacing.sm }}>
      {comments && (off.length > 0 || lost) ? (
        <View testID="comments-off-diff" style={{ gap: spacing.xs }}>
          <Text variant="labelMedium" style={{ color: theme.colors.onSurfaceVariant }}>
            {t("review.comment.offDiff")}
          </Text>
          {off.map((c) => (
            <CommentCard key={c.id} comment={c} tools={comments} control={control} />
          ))}
          {lost ? (
            <>
              <Text variant="labelSmall">{t("review.comment.at", { side: lost.side, line: lost.line })}</Text>
              <EditorFor target={lost} control={control} busy={comments.busy} save={(draft) => comments.onAdd(lost, draft)} />
            </>
          ) : null}
        </View>
      ) : null}
      <DiffBody diff={diff} onShowAnyway={onShowAnyway} tools={comments} control={control} />
    </View>
  );
}

function DiffBody({ diff, onShowAnyway, tools, control }: { diff: FileDiff; onShowAnyway?: () => void; tools?: CommentTools; control: EditorControl }) {
  const t = useT();
  switch (diff.kind) {
    case "text":
      return diff.hunks.length === 0 ? <Note id="changes.diff.unchanged" /> : <View style={{ gap: spacing.sm }}>{diff.hunks.map((h, i) => <HunkView key={i} hunk={h} tools={tools} control={control} />)}</View>;
    case "binary":
      return <Note id="changes.diff.binary" />;
    case "not_utf8":
      return <Note id="changes.diff.notText" />;
    case "mode_only":
      return <Note id="changes.diff.modeOnly" />;
    case "too_large":
      return (
        <View style={{ gap: spacing.sm, alignItems: "flex-start" }}>
          <Note id="changes.diff.tooLarge" values={{ added: diff.added, removed: diff.removed }} />
          {onShowAnyway ? (
            <Button mode="outlined" compact testID="diff-show-anyway" onPress={onShowAnyway} accessibilityLabel={t("changes.diff.showAnyway")}>
              {t("changes.diff.showAnyway")}
            </Button>
          ) : null}
        </View>
      );
    default:
      return assertNever(diff);
  }
}
