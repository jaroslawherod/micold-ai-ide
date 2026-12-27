// One file's unified diff (#2098, FR-007): hunks with old and new line numbers, added and removed
// lines marked by a sign as well as a tint, a note for what has no text to show, and a "show anyway"
// action for a diff over the size limits. Long lines wrap. With `comments` (#2061 M5f1) each line can
// take a review comment, and the file's comments show under the line they end on; one whose line is
// not in the diff is listed above the hunks, so none is hidden. Past the first lines, a large diff is
// plain text until it is scrolled to (#2370).
import React, { useMemo, useRef, useState } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { DiffLine, FileDiff, Hunk, ReviewComment } from "@micold/protocol";
import { assertNever } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import type { AppTheme } from "../../theme/buildTheme";
import { spacing } from "../../theme/tokens.generated";
import { AppButton, AppText } from "../../ui";
import { Deferred } from "../../ui/Deferred";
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

/** Lines mounted together, and how many lines of a diff are mounted before any is scrolled to
 *  (#2370): a large diff costs what is looked at, not what it holds. */
const CHUNK_LINES = 100;
const EAGER_LINES = 300;

const tintOf = (theme: AppTheme) => ({ context: undefined, added: theme.extraColors.diffAdded, removed: theme.extraColors.diffRemoved }) as const;

/** A line number's column, its digits against the end. */
function LineNumber({ testID, n }: { testID: string; n?: number }) {
  return (
    <View style={{ width: NUMBER_WIDTH, alignItems: "flex-end", flexShrink: 0 }}>
      <AppText testID={testID} role="code" tone="muted">
        {n ?? ""}
      </AppText>
    </View>
  );
}

/** Five digits at the code size, narrow enough for the panel. */
const NUMBER_WIDTH = 40;
/** Where a line's text starts when there is no comment button: past both number columns. */
const TEXT_INSET = NUMBER_WIDTH * 2 + spacing.sm * 2;

type Comments = ReadonlyMap<string, readonly ReviewComment[]>;

/** The comments by the side and number of the line they end on, so each line looks up its own. */
function byEnd(comments: readonly ReviewComment[]): Comments {
  const map = new Map<string, ReviewComment[]>();
  for (const c of comments) {
    const key = `${c.side}:${c.end}`;
    map.set(key, [...(map.get(key) ?? []), c]);
  }
  return map;
}

function commentsUnder(index: Comments, line: DiffLine): ReviewComment[] {
  return [...(index.get(`old:${line.old}`) ?? []), ...(index.get(`new:${line.new}`) ?? [])].filter((c) => endsOn(c, line));
}

/** Whether the open editor belongs under one of `lines`. */
function editorWithin(lines: Hunk["lines"], index: Comments, editing: Editing | undefined): boolean {
  if (!editing) return false;
  return lines.some((line) => {
    if (editing.kind === "edit") return commentsUnder(index, line).some((c) => c.id === editing.id);
    const at = commentLineOf(line);
    return at !== undefined && sameLine(at, editing.at);
  });
}

interface LinesProps {
  hunk: Hunk;
  start: number;
  eager: boolean;
  index: Comments;
  tools?: CommentTools;
  /** The open editor when it is under one of these lines, so typing renders only them. */
  editing?: Editing;
  set: EditorControl["set"];
  /** The open editor wherever it is, which Shift widens. */
  latest: React.RefObject<Editing | undefined>;
}

const Lines = React.memo(function Lines({ hunk, start, eager, index, tools, editing, set, latest }: LinesProps) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const tint = tintOf(theme);
  const control: EditorControl = { editing, set };
  const last = hunk.lines.length - 1;
  const lines = hunk.lines.slice(start, start + CHUNK_LINES);
  const rows = () =>
    lines.map((line, offset) => {
      const i = start + offset;
      const noNewline = i === last && (line.kind === "removed" ? hunk.oldNoNewline : line.kind === "added" ? hunk.newNoNewline : hunk.oldNoNewline || hunk.newNoNewline);
      const at = tools ? commentLineOf(line) : undefined;
      return (
        <View key={i}>
          <View testID={`diff-line-${line.kind}`} style={{ flexDirection: "row", gap: spacing.sm, backgroundColor: tint[line.kind] }}>
            {tools ? at ? <AddCommentButton at={at} onPress={(shift) => set(openAt(hunk.lines, latest.current, at, shift))} /> : <View style={{ width: 24 }} /> : null}
            <LineNumber testID="diff-old" n={line.old} />
            <LineNumber testID="diff-new" n={line.new} />
            <View style={{ flex: 1, minWidth: 0 }}>
              <AppText role="code" accessibilityLabel={line.kind === "context" ? undefined : `${t(`changes.diff.${line.kind}`)}: ${line.text}`}>
                {`${SIGN[line.kind]} ${line.text}`}
              </AppText>
            </View>
          </View>
          {noNewline ? (
            <View style={{ paddingStart: TEXT_INSET }}>
              <AppText testID="diff-no-newline" role="caption" tone="muted">
                {t("changes.diff.noNewline")}
              </AppText>
            </View>
          ) : null}
          {tools ? commentsUnder(index, line).map((c) => <CommentCard key={c.id} comment={c} tools={tools} control={control} />) : null}
          {tools && at ? <EditorFor target={at} control={control} busy={tools.busy} save={(draft) => tools.onAdd(savedAt(hunk.lines, editing, at), draft)} /> : null}
        </View>
      );
    });
  return (
    <Deferred
      eager={eager}
      placeholder={
        <View style={{ paddingStart: TEXT_INSET }}>
          <AppText testID="diff-deferred" role="code">
            {lines.map((line) => `${SIGN[line.kind]} ${line.text}`).join("\n")}
          </AppText>
        </View>
      }
    >
      {rows}
    </Deferred>
  );
});

/** `before`: the lines of the hunks above this one. */
function HunkView({ hunk, before, index, tools, control, latest }: { hunk: Hunk; before: number; index: Comments; tools?: CommentTools; control: EditorControl; latest: React.RefObject<Editing | undefined> }) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const header = `@@ -${hunk.oldStart},${hunk.oldLen} +${hunk.newStart},${hunk.newLen} @@${hunk.section ? ` ${hunk.section}` : ""}`;
  const starts = Array.from({ length: Math.ceil(hunk.lines.length / CHUNK_LINES) }, (_, i) => i * CHUNK_LINES);
  return (
    <View testID="diff-hunk" accessibilityLabel={t("changes.diff.hunk", { header })} style={{ gap: 0 }}>
      <View style={{ paddingVertical: spacing.xs, backgroundColor: theme.extraColors.surfaceContainer }}>
        <AppText testID="diff-hunk-header" role="code" tone="muted">
          {header}
        </AppText>
      </View>
      {starts.map((start) => {
        const lines = hunk.lines.slice(start, start + CHUNK_LINES);
        const editing = editorWithin(lines, index, control.editing) ? control.editing : undefined;
        // A commented line is mounted at once, so the comment shows and the drawer can reach it.
        const eager = before + start < EAGER_LINES || editing !== undefined || (tools !== undefined && lines.some((l) => commentsUnder(index, l).length > 0));
        return <Lines key={start} hunk={hunk} start={start} eager={eager} index={index} tools={tools} editing={editing} set={control.set} latest={latest} />;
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
    <AppText testID="diff-note">{t(id, values)}</AppText>
  );
}

/** The lines of `diff` a comment can be under. */
const linesOf = (diff: FileDiff) => (diff.kind === "text" ? diff.hunks.flatMap((h) => h.lines) : []);

/** Memoised: the view around it is rendered again for much that leaves the diff as it was (#2370). */
export const DiffView = React.memo(function DiffView({ diff, onShowAnyway, comments, editor }: DiffViewProps) {
  const t = useT();
  const [own, setOwn] = useState<Editing | undefined>(undefined);
  const control: EditorControl = editor ?? { editing: own, set: setOwn };
  const { editing } = control;
  const lines = useMemo(() => linesOf(diff), [diff]);
  const index = useMemo(() => byEnd(comments?.comments ?? []), [comments]);
  const off = useMemo(() => {
    if (!comments) return [];
    const under = new Set(lines.flatMap((l) => commentsUnder(index, l)));
    return comments.comments.filter((c) => !under.has(c));
  }, [comments, lines, index]);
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
          <AppText role="labelMedium" tone="muted">
            {t("review.comment.offDiff")}
          </AppText>
          {off.map((c) => (
            <CommentCard key={c.id} comment={c} tools={comments} control={control} />
          ))}
          {lost ? (
            <>
              <AppText role="caption">{t("review.comment.at", { side: lost.side, line: lost.line })}</AppText>
              <EditorFor target={lost} control={control} busy={comments.busy} save={(draft) => comments.onAdd(lost, draft)} />
            </>
          ) : null}
        </View>
      ) : null}
      <DiffBody diff={diff} onShowAnyway={onShowAnyway} index={index} tools={comments} control={control} />
    </View>
  );
});

function DiffBody({ diff, onShowAnyway, index, tools, control }: { diff: FileDiff; onShowAnyway?: () => void; index: Comments; tools?: CommentTools; control: EditorControl }) {
  const t = useT();
  const latest = useRef(control.editing);
  latest.current = control.editing;
  switch (diff.kind) {
    case "text":
      return diff.hunks.length === 0 ? <Note id="changes.diff.unchanged" /> : <View style={{ gap: spacing.sm }}>{diff.hunks.map((h, i) => <HunkView key={i} hunk={h} before={diff.hunks.slice(0, i).reduce((n, x) => n + x.lines.length, 0)} index={index} tools={tools} control={control} latest={latest} />)}</View>;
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
            <AppButton emphasis="tonal" testID="diff-show-anyway" label={t("changes.diff.showAnyway")} onPress={onShowAnyway} />
          ) : null}
        </View>
      );
    default:
      return assertNever(diff);
  }
}
