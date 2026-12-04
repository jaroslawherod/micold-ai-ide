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
import { AddCommentButton, CommentCard, CommentEditor, commentLineOf, endsOn, type CommentTools } from "./LineComments";

const SIGN = { context: " ", added: "+", removed: "-" } as const;

/** The line whose comment editor is open: `<side>:<number>`. */
type Writing = { open?: string; set: React.Dispatch<React.SetStateAction<string | undefined>> };

function HunkView({ hunk, tools, writing }: { hunk: Hunk; tools?: CommentTools; writing: Writing }) {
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
        const key = at ? `${at.side}:${at.line}` : undefined;
        return (
          <View key={i}>
            <View testID={`diff-line-${line.kind}`} style={{ flexDirection: "row", gap: spacing.sm, backgroundColor: tint[line.kind] }}>
              {tools ? at ? <AddCommentButton at={at} onPress={() => writing.set(key)} /> : <View style={{ width: 24 }} /> : null}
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
            {tools
              ? tools.comments.filter((c) => endsOn(c, line)).map((c) => <CommentCard key={c.id} comment={c} tools={tools} />)
              : null}
            {tools && at && writing.open === key ? (
              <CommentEditor
                busy={tools.busy}
                onCancel={() => writing.set(undefined)}
                onSave={(text) => {
                  // Closes this line's editor only: another may have been opened while the save ran.
                  void tools.onAdd(at, text).then((ok) => ok && writing.set((now) => (now === key ? undefined : now)));
                }}
              />
            ) : null}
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
}

function Note({ id, values }: { id: MessageId; values?: Record<string, number> }) {
  const t = useT();
  return (
    <Text testID="diff-note" variant="bodyMedium">
      {t(id, values)}
    </Text>
  );
}

/** The comments whose line no hunk of `diff` shows. */
function offDiff(diff: FileDiff, tools: CommentTools) {
  const lines = diff.kind === "text" ? diff.hunks.flatMap((h) => h.lines) : [];
  return tools.comments.filter((c) => !lines.some((l) => endsOn(c, l)));
}

export function DiffView({ diff, onShowAnyway, comments }: DiffViewProps) {
  const t = useT();
  const theme = useTheme();
  const [open, set] = useState<string | undefined>(undefined);
  const off = comments ? offDiff(diff, comments) : [];
  return (
    <View style={{ gap: spacing.sm }}>
      {comments && off.length > 0 ? (
        <View testID="comments-off-diff" style={{ gap: spacing.xs }}>
          <Text variant="labelMedium" style={{ color: theme.colors.onSurfaceVariant }}>
            {t("review.comment.offDiff")}
          </Text>
          {off.map((c) => (
            <CommentCard key={c.id} comment={c} tools={comments} />
          ))}
        </View>
      ) : null}
      <DiffBody diff={diff} onShowAnyway={onShowAnyway} tools={comments} writing={{ open, set }} />
    </View>
  );
}

function DiffBody({ diff, onShowAnyway, tools, writing }: { diff: FileDiff; onShowAnyway?: () => void; tools?: CommentTools; writing: Writing }) {
  const t = useT();
  switch (diff.kind) {
    case "text":
      return diff.hunks.length === 0 ? <Note id="changes.diff.unchanged" /> : <View style={{ gap: spacing.sm }}>{diff.hunks.map((h, i) => <HunkView key={i} hunk={h} tools={tools} writing={writing} />)}</View>;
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
