// The Changes view of one worktree or project root (#2098, FR-007, FR-009): a header with the
// branch, what it is compared with, ahead and behind and the PR/CI badge as the sidebar shows it,
// then the changed files and the selected file's diff. Refresh re-reads them; an offline daemon
// leaves the last list on screen, marked stale (FR-008). The review (#2061 M5f1): reviewed marks on
// the rows and above the diff, line comments in the diff, and the send bar. A location whose review
// row has a pull request can switch the source to it (#2061 M5f2): its files, diffs, marks and comments.
// It opens on the first file's diff; from 600 px the list and the diff sit side by side (2174 FR-030).
import React, { useCallback, useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { SegmentedButtons, useTheme } from "react-native-paper";
import type { ChangeList, Location, PrHead, Project, PullRequestBadge, ReviewComment } from "@micold/protocol";
import { ChangedFileList } from "./ChangedFileList";
import { BACK_ICON, IconAction } from "../../ui/IconAction";
import { AppBanner, AppButton, AppPill, AppText, type BannerTone } from "../../ui";
import { EmptyState } from "../../ui/EmptyState";
import { DiffView } from "./DiffView";
import { ReviewBadges } from "./ReviewBadges";
import { useT } from "../../i18n/IntlProvider";
import { locationTitle } from "../workspaces/worktreeLabel";
import type { MessageId } from "../../i18n/catalog";
import { isWide, useLayout } from "../../theme/layout";
import type { AppTheme } from "../../theme/buildTheme";
import { spacing } from "../../theme/tokens.generated";
import { isEditor, type CommentTools, type Editing, type EditorControl } from "./LineComments";
import { useMayChange } from "../../platform/api/useMayChange";
import { WhenMayChange } from "../../ui/WhenMayChange";
import { MarkToggle, ReviewBar, commentsOf, marksOf } from "./ReviewBar";
import { ReviewDrawer } from "./ReviewDrawer";
import { TaskFeedbackBar } from "./TaskFeedbackBar";
import { useReview } from "./useReview";
import { useReviewStatus, type ReviewState } from "./useReviewStatus";
import { useChanges, type Listing } from "./useChanges";

/** A state of the list or the diff: a banner when something is wrong (R-STATE-3), else a line of text. */
function Notice({ id, values, tone, testID }: { id: MessageId; values?: Record<string, string>; tone?: Extract<BannerTone, "warning" | "error">; testID?: string }) {
  const t = useT();
  if (tone) {
    const banner = <AppBanner tone={tone} text={t(id, values)} testID={testID ?? "changes-diff-failed"} />;
    // An error banner is an alert by itself; a stale list is announced as one too.
    return tone === "error" ? banner : <View accessible accessibilityRole="alert">{banner}</View>;
  }
  return (
    <View testID={testID} accessible accessibilityRole="text" style={{ padding: spacing.md }}>
      <AppText>{t(id, values)}</AppText>
    </View>
  );
}

function baseText(list: ChangeList, t: ReturnType<typeof useT>): string {
  switch (list.base.kind) {
    case "merge_base":
      return t("changes.baseMergeBase", { branch: list.base.branch });
    case "head":
      return t("changes.baseHead");
    case "unknown":
      return t("changes.baseUnknown");
  }
}

const readingOf = (review: ReviewState) => (review.kind === "ready" || review.kind === "failed" ? review.reading : undefined);

/** `pr`: the pull request shown, with the head its open diff was read at once one is. */
function Header({ location, list, review, pr }: { location: Location; list?: Listing; review: ReviewState; pr?: { badge: PullRequestBadge; head?: PrHead } }) {
  const t = useT();
  const reading = readingOf(review);
  return (
    <View testID="changes-header" style={{ gap: spacing.xs }}>
      {pr ? (
        <>
          <AppText testID="changes-pr-title">{t("changes.pr.title", { number: pr.badge.number, title: pr.head?.title ?? pr.badge.title })}</AppText>
          {pr.head ? (
            <AppText testID="changes-pr-head" role="caption" tone="muted">
              {t("changes.pr.head", { commit: pr.head.headCommit.slice(0, 7) })}
            </AppText>
          ) : null}
        </>
      ) : null}
      {list && "base" in list ? (
        <>
          <AppText testID="changes-branch">{list.branch ? t("changes.branch", { branch: list.branch }) : t("changes.noBranch")}</AppText>
          <AppText testID="changes-base" role="caption" tone="muted">
            {baseText(list, t)}
          </AppText>
          {list.ahead !== undefined && list.behind !== undefined ? (
            <AppText testID="changes-ahead-behind" role="caption" tone="muted">
              {t("changes.aheadBehind", { ahead: list.ahead, behind: list.behind })}
            </AppText>
          ) : null}
        </>
      ) : null}
      {reading && !reading.pullRequests ? (
        <AppText testID="review-off" role="caption" tone="muted" accessibilityLabel={t("review.prOffHint")}>
          {t("review.prOff")}
        </AppText>
      ) : null}
      {review.kind === "failed" ? (
        <AppText testID="review-failed" role="caption" tone="muted">
          {t("review.failed", { reason: t(review.reason) })}
        </AppText>
      ) : null}
      {reading?.rows.get(location.id) ? <ReviewBadges review={reading.rows.get(location.id)!} /> : null}
    </View>
  );
}

export interface ChangesViewProps {
  project: Project;
  location: Location;
  /** The board task whose changes these are (#3178): the pull request is shown first, and the send
   * is the task's feedback. */
  task?: string;
  onClose: () => void;
  /** The pane's width; the window's when absent. The list and the diff sit side by side only in a
   * pane of `BREAKPOINT` or more, so beside the sidebar the diff keeps a usable width (Review A
   * M1b F1). */
  width?: number;
  /** Below `BREAKPOINT`, the file shown as its own level (`&file=`), the list when undefined (2174
   * FR-030); with `onFile`, a tapped file opens there, and its back arrow calls `onFile(undefined)`. */
  file?: string;
  onFile?: (path: string | undefined) => void;
  /** In the panel beside the conversation (#2381 M5.5), which is closed rather than gone back from. */
  panel?: boolean;
}

/** Working tree or Pull request #n: shown while the location's review row has a pull request. */
function SourceSwitch({ number, pr, onChange }: { number: number; pr: boolean; onChange: (pr: boolean) => void }) {
  const t = useT();
  const worktree = t("changes.source.workingTree");
  const request = t("changes.source.pr", { number });
  return (
    <View testID="changes-source" accessibilityLabel={t("changes.source.label")}>
      <SegmentedButtons
        density="small"
        value={pr ? "pr" : "worktree"}
        onValueChange={(v) => onChange(v === "pr")}
        buttons={[
          { value: "worktree", label: worktree, testID: "changes-source-worktree", accessibilityLabel: worktree },
          { value: "pr", label: request, testID: "changes-source-pr", accessibilityLabel: request },
        ]}
      />
    </View>
  );
}

/** react-native-web passes `sticky` to the DOM; the native types lack it. */
const STICKY = { position: "sticky", top: 0, zIndex: 1 } as object;

/** The file list's width beside the diff, in a pane of `BREAKPOINT` or more. */
const LIST_WIDTH = 320;

export function ChangesView({ project, location, task, onClose, width, file, onFile, panel = false }: ChangesViewProps) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  // A viewer reads the diffs and cannot review: no send, mark, drawer or line comment (#1736 FR-004).
  const mayChange = useMayChange();
  const { width: windowWidth } = useLayout();
  const wide = isWide(width ?? windowWidth);
  // Below the breakpoint the list and a file's diff are two levels (2174 FR-030): the address names the file.
  const levels = !wide && onFile !== undefined;
  // The header's PR and CI badge, and the pull request the source switch offers; a Refresh
  // (`generation`) reads it again with the list.
  const [generation, setGeneration] = useState(0);
  const status = useReviewStatus(project, location.id, true, generation);
  // The row's pull request as last read: a re-read (a Refresh) or a failed one keeps it, so the
  // pull request shown does not drop to the working tree while the status is read again.
  const reading = readingOf(status);
  const fresh = reading ? { location: location.id, badge: reading.rows.get(location.id)?.pullRequest } : undefined;
  const [held, setHeld] = useState<typeof fresh>(undefined);
  if (fresh && (held?.location !== fresh.location || held.badge?.number !== fresh.badge?.number || held.badge?.title !== fresh.badge?.title)) setHeld(fresh);
  const badge = (fresh ?? (held?.location === location.id ? held : undefined))?.badge;
  // The pull request picked, by location and number: another location, or the row no longer having
  // that pull request, falls back to the working tree.
  const [picked, setPicked] = useState<{ location: string; number: number } | undefined>(undefined);
  // A task's review opens on its pull request; the switch still offers the working tree (#3178).
  const chosen = picked?.location === location.id ? picked.number : task ? badge?.number : undefined;
  const pr = badge && chosen === badge.number ? badge.number : undefined;
  const changes = useChanges(project, location, pr);
  const review = useReview(project, location, pr);
  const { list, selected, diff } = changes;
  const { refresh: refreshChanges } = changes;
  const { refresh: refreshReview } = review;
  const refresh = useCallback(() => {
    setGeneration((g) => g + 1);
    refreshChanges();
    refreshReview();
  }, [refreshChanges, refreshReview]);
  // The review drawer (#2061 M5f3): a comment it opens is waited for until the list of its source is
  // read, then its file is selected and its card marked; a file no longer changed is named.
  const [drawer, setDrawer] = useState(false);
  type Target = { location: string; pr?: number; path: string; id: string };
  const [wanted, setWanted] = useState<Target | undefined>(undefined);
  const [focus, setFocus] = useState<Target | undefined>(undefined);
  const [missing, setMissing] = useState<string | undefined>(undefined);
  const { select } = changes;
  useEffect(() => {
    if (!wanted) return;
    // The source it asked for is not the one shown (the user switched, or it is not reachable), or its list failed.
    if (wanted.location !== location.id || wanted.pr !== pr || (list.kind === "failed" && list.pr === wanted.pr)) {
      setWanted(undefined);
      return;
    }
    if (list.kind !== "ready" || list.pr !== wanted.pr) return;
    const file = list.list.files.find((f) => f.path === wanted.path);
    setWanted(undefined);
    if (file) {
      select(file);
      // A narrow view shows the comment's file at its own level (review F3).
      if (levels) onFile?.(file.path);
      setFocus(wanted);
    } else {
      setMissing(wanted.path);
    }
  }, [wanted, list, location.id, pr, select, levels, onFile]);
  // Notes of one location or one opening of the drawer do not outlive it.
  useEffect(() => {
    setMissing(undefined);
    setFocus(undefined);
    setWanted(undefined);
  }, [location.id]);
  const openComment = useCallback(
    (c: ReviewComment) => {
      setMissing(undefined);
      setWanted({ location: location.id, pr: c.pr, path: c.path, id: c.id });
      if (c.pr !== pr) setPicked({ location: location.id, number: c.pr ?? 0 });
    },
    [location.id, pr],
  );
  const filesNow = list.kind === "ready" ? list.list.files : undefined;
  useEffect(() => {
    if (!levels || file === undefined || !filesNow || selected?.path === file) return;
    const named = filesNow.find((f) => f.path === file);
    // A file the list does not hold (an old link) goes back to the list (review F4).
    if (named) select(named);
    else onFile?.(undefined);
  }, [levels, file, filesNow, selected?.path, select, onFile]);
  const showList = !levels || file === undefined;
  const showDiff = !levels || file !== undefined;
  const entry = review.state.kind === "ready" ? review.state.entry : undefined;
  const marks = useMemo(() => (entry ? marksOf(entry, pr) : undefined), [entry, pr]);
  // The pull request as the open diff was read from it.
  const head = diff.kind === "ready" ? diff.pr : undefined;
  const path = selected?.path;
  // The open comment editor of the selected file and source, kept here so that the diff being read
  // again (a Refresh, Show anyway, the same row pressed again) does not throw its text away. A new
  // comment's editor on a pull request keeps the head its line was read at (`head`): a re-read at a
  // later head leaves the comment anchored where its line and quote came from.
  const [editor, setEditor] = useState<{ location: string; path: string; pr?: number; head?: PrHead; editing?: Editing }>({ location: "", path: "" });
  const locationId = location.id;
  const mine = editor.location === locationId && editor.path === path && editor.pr === pr;
  // The setter outlives the typing, so the diff's lines that hold no editor are not rendered again (#2370).
  const setEditing = useCallback<EditorControl["set"]>(
    (next) =>
      setEditor((was) => {
        const held = was.location === locationId && was.path === path && was.pr === pr;
        // An update (typing, closing after a save) of an editor the user has since left changes nothing.
        if (path === undefined || (typeof next === "function" && !held)) return was;
        const now = typeof next === "function" ? next(was.editing) : next;
        // Opening an editor takes the head of the diff shown now; typing in it keeps the one it opened on.
        const kept = typeof next === "function" && now?.kind === "add" && isEditor(was.editing, now.at);
        return { location: locationId, path, pr, head: now?.kind === "add" ? (kept ? was.head : head) : undefined, editing: now };
      }),
    [locationId, path, pr, head],
  );
  const control = useMemo((): EditorControl | undefined => {
    // No `mayChange` gate: a viewer's `tools` (below) are undefined, so no comment or editor is drawn and
    // DiffView's own fallback control is never used (#1736 T034).
    if (path === undefined) return undefined;
    return { editing: mine ? editor.editing : undefined, set: setEditing };
  }, [editor, mine, path, setEditing]);
  const anchor = mine && editor.head ? editor.head : head;
  // `review` itself is a new object on every render; its parts are not.
  const { busy, add, setText, remove } = review;
  const tools = useMemo((): CommentTools | undefined => {
    if (!mayChange || !entry || path === undefined) return undefined;
    return {
      comments: commentsOf(entry, pr).filter((c) => c.path === path),
      busy,
      onAdd: (at, text) => add(path, at, text, anchor && { number: anchor.number, headBranch: anchor.headBranch, headCommit: anchor.headCommit }),
      onEdit: setText,
      onDelete: remove,
      focus: focus?.location === locationId && focus.path === path && focus.pr === pr ? focus.id : undefined,
    };
  }, [mayChange, entry, path, busy, add, setText, remove, pr, anchor, focus, locationId]);
  return (
    <View testID="changes-view" style={{ gap: spacing.md }}>
      {/* In the panel it stays at the top while the panel scrolls, its close button at the end (the mockup). */}
      <View testID="changes-pane-header" style={[{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }, panel ? [STICKY, { backgroundColor: theme.extraColors.surfaceContainerLow }] : null]}>
        {panel ? null : <IconAction icon={BACK_ICON} mirrored label={t("changes.closeLabel")} onPress={onClose} testID="changes-close" />}
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="heading">{t("changes.title", { name: locationTitle(location, t) })}</AppText>
        </View>
        {panel && list.kind === "ready" ? <AppPill testID="changes-count" label={t("changes.fileCount", { count: list.list.total })} /> : null}
        <IconAction icon="refresh" label={t("changes.refreshLabel")} onPress={refresh} disabled={changes.refreshing} testID="changes-refresh" />
        {panel ? <IconAction icon="close" label={t("changes.closeLabel")} onPress={onClose} testID="changes-close" /> : null}
      </View>
      {badge ? <SourceSwitch number={badge.number} pr={pr !== undefined} onChange={(on) => {
            setWanted(undefined);
            setPicked({ location: location.id, number: on ? badge.number : 0 });
          }} /> : null}
      <Header location={location} list={list.kind === "ready" ? list.list : undefined} review={status} pr={pr !== undefined && badge ? { badge, head } : undefined} />
      <WhenMayChange>
        <ReviewBar review={review} files={list.kind === "ready" ? list.list.files : undefined} total={list.kind === "ready" ? list.list.total : undefined} noSend={task !== undefined} />
        {task ? <TaskFeedbackBar task={task} review={review} pr={badge?.number} /> : null}
      </WhenMayChange>
      {entry && mayChange ? (
        <View style={{ flexDirection: "row" }}>
          <AppButton testID="review-drawer-toggle" label={t("review.drawer.toggle", { count: entry.comments.length })} onPress={() => setDrawer((on) => !on)} expanded={drawer} accessibilityLabel={t("review.drawer.toggleLabel", { count: entry.comments.length })} />
        </View>
      ) : null}
      {entry && drawer && mayChange ? (
        <ReviewDrawer comments={entry.comments} review={review} reachable={(n) => n === undefined || n === badge?.number} onOpen={openComment} onClose={() => {
            setDrawer(false);
            setMissing(undefined);
            setFocus(undefined);
            setWanted(undefined);
          }} missing={missing} />
      ) : null}
      {list.kind === "loading" ? <Notice id="changes.loading" /> : null}
      {list.kind === "failed" ? <Notice testID="changes-failed" id={list.offline ? "changes.offline" : "changes.failed"} values={{ reason: t(list.reason) }} tone="error" /> : null}
      {list.kind === "ready" && list.stale ? <Notice testID="changes-stale" id="changes.stale" tone="warning" /> : null}
      {list.kind === "ready" && list.error ? <Notice testID="changes-failed" id="changes.failed" values={{ reason: t(list.error) }} tone="error" /> : null}
      {changes.dropped ? <Notice testID="changes-dropped" id="changes.dropped" values={{ path: changes.dropped }} /> : null}
      {list.kind === "ready" && list.list.files.length === 0 ? <EmptyState icon="file-check-outline" title={t("changes.empty")} text={t("changes.emptyHint")} /> : null}
      {list.kind === "ready" && list.list.files.length > 0 ? (
        <View testID="changes-body" style={wide ? { flexDirection: "row", alignItems: "flex-start", gap: spacing.md } : { gap: spacing.md }}>
          {showList ? (
            <View testID="changes-list" style={wide ? { width: LIST_WIDTH, flexShrink: 0 } : undefined}>
              <ChangedFileList files={list.list.files} selected={selected?.path} onSelect={(picked) => {
                  setWanted(undefined);
                  changes.select(picked);
                  if (levels) onFile(picked.path);
                }} omitted={list.list.omitted} reviewed={marks} />
            </View>
          ) : null}
          {showDiff ? (
          <View testID="changes-diff" accessibilityLabel={selected ? t("changes.diff.label", { path: selected.path }) : undefined} style={wide ? { flex: 1, minWidth: 0, gap: spacing.sm } : [{ gap: spacing.sm }, levels ? null : { borderTopWidth: 1, borderColor: theme.colors.outlineVariant, paddingTop: spacing.sm }]}>
            {levels ? (
              <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
                <IconAction icon={BACK_ICON} mirrored label={t("changes.file.back")} onPress={() => onFile(undefined)} testID="changes-file-back" />
                <View style={{ flex: 1, minWidth: 0 }}>
                  <AppText role="bodyStrong" numberOfLines={1}>
                    {file}
                  </AppText>
                </View>
              </View>
            ) : null}
            {diff.kind === "idle" ? <Notice id="changes.diff.select" /> : null}
            {selected ? (
              <WhenMayChange>
                <MarkToggle review={review} path={selected.path} />
              </WhenMayChange>
            ) : null}
            {diff.kind === "loading" ? <Notice id="changes.diff.loading" /> : null}
            {diff.kind === "failed" ? <Notice id="changes.diff.failed" values={{ reason: t(diff.reason) }} tone="error" /> : null}
            {diff.kind === "ready" && list.stale ? <Notice testID="changes-diff-stale" id="changes.diff.stale" /> : null}
            {diff.kind === "ready" ? (
              <ScrollView horizontal={false}>
                <DiffView key={selected?.path} diff={diff.diff} onShowAnyway={changes.showAnyway} comments={tools} editor={control} />
              </ScrollView>
            ) : null}
          </View>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}
