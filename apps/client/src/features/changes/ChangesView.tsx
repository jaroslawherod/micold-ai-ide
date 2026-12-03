// The Changes view of one worktree or project root (#2098, FR-007, FR-009): a header with the
// branch, what it is compared with, ahead and behind and the PR/CI badge as the sidebar shows it,
// then the changed files and the selected file's diff. Refresh re-reads them; an offline daemon
// leaves the last list on screen, marked stale (FR-008).
import React from "react";
import { ScrollView, View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { ChangeList, Location, Project } from "@micold/protocol";
import { ChangedFileList } from "../../components/ChangedFileList";
import { DiffView } from "../../components/DiffView";
import { ReviewBadges } from "../../components/ReviewBadges";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useReviewStatus } from "../review/useReviewStatus";
import { useChanges } from "./useChanges";

function Notice({ id, values, alert = false, testID }: { id: MessageId; values?: Record<string, string>; alert?: boolean; testID?: string }) {
  const t = useT();
  return (
    <View testID={testID} accessible accessibilityRole={alert ? "alert" : "text"} style={{ padding: spacing.md }}>
      <Text variant="bodyMedium">{t(id, values)}</Text>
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

function Header({ project, location, list, generation }: { project: Project; location: Location; list?: ChangeList; generation: number }) {
  const t = useT();
  const theme = useTheme();
  const review = useReviewStatus(project, location.id, true, generation);
  const reading = review.kind === "ready" || review.kind === "failed" ? review.reading : undefined;
  const muted = { color: theme.colors.onSurfaceVariant };
  return (
    <View testID="changes-header" style={{ gap: spacing.xs }}>
      {list ? (
        <>
          <Text testID="changes-branch" variant="bodyMedium">
            {list.branch ? t("changes.branch", { branch: list.branch }) : t("changes.noBranch")}
          </Text>
          <Text testID="changes-base" variant="bodySmall" style={muted}>
            {baseText(list, t)}
          </Text>
          {list.ahead !== undefined && list.behind !== undefined ? (
            <Text testID="changes-ahead-behind" variant="bodySmall" style={muted}>
              {t("changes.aheadBehind", { ahead: list.ahead, behind: list.behind })}
            </Text>
          ) : null}
        </>
      ) : null}
      {reading && !reading.pullRequests ? (
        <Text testID="review-off" variant="labelSmall" accessibilityLabel={t("review.prOffHint")} style={muted}>
          {t("review.prOff")}
        </Text>
      ) : null}
      {review.kind === "failed" ? (
        <Text testID="review-failed" variant="labelSmall" style={muted}>
          {t("review.failed", { reason: t(review.reason) })}
        </Text>
      ) : null}
      {reading?.rows.get(location.id) ? <ReviewBadges review={reading.rows.get(location.id)!} /> : null}
    </View>
  );
}

export interface ChangesViewProps {
  project: Project;
  location: Location;
  onClose: () => void;
}

export function ChangesView({ project, location, onClose }: ChangesViewProps) {
  const t = useT();
  const changes = useChanges(project, location);
  const { list, selected, diff } = changes;
  return (
    <View testID="changes-view" style={{ gap: spacing.md }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, flexWrap: "wrap" }}>
        <Button mode="text" compact testID="changes-close" onPress={onClose} accessibilityLabel={t("changes.closeLabel")}>
          {t("changes.close")}
        </Button>
        <Text variant="titleMedium" accessibilityRole="header" style={{ flex: 1, minWidth: 0 }}>
          {t("changes.title", { name: location.name })}
        </Text>
        <Button mode="outlined" compact testID="changes-refresh" onPress={changes.refresh} loading={changes.refreshing} disabled={changes.refreshing} accessibilityLabel={t("changes.refreshLabel")}>
          {t("changes.refresh")}
        </Button>
      </View>
      <Header project={project} location={location} list={list.kind === "ready" ? list.list : undefined} generation={changes.generation} />
      {list.kind === "loading" ? <Notice id="changes.loading" /> : null}
      {list.kind === "failed" ? <Notice testID="changes-failed" id={list.offline ? "changes.offline" : "changes.failed"} values={{ reason: t(list.reason) }} alert /> : null}
      {list.kind === "ready" && list.stale ? <Notice testID="changes-stale" id="changes.stale" alert /> : null}
      {list.kind === "ready" && list.error ? <Notice testID="changes-failed" id="changes.failed" values={{ reason: t(list.error) }} alert /> : null}
      {changes.dropped ? <Notice testID="changes-dropped" id="changes.dropped" values={{ path: changes.dropped }} /> : null}
      {list.kind === "ready" && list.list.files.length === 0 ? <Notice id="changes.empty" /> : null}
      {list.kind === "ready" && list.list.files.length > 0 ? (
        <View style={{ gap: spacing.md }}>
          <ChangedFileList files={list.list.files} selected={selected?.path} onSelect={changes.select} omitted={list.list.omitted} />
          <View testID="changes-diff" accessibilityLabel={selected ? t("changes.diff.label", { path: selected.path }) : undefined} style={{ gap: spacing.sm }}>
            {diff.kind === "idle" ? <Notice id="changes.diff.select" /> : null}
            {diff.kind === "loading" ? <Notice id="changes.diff.loading" /> : null}
            {diff.kind === "failed" ? <Notice id="changes.diff.failed" values={{ reason: t(diff.reason) }} alert /> : null}
            {diff.kind === "ready" && list.stale ? <Notice testID="changes-diff-stale" id="changes.diff.stale" /> : null}
            {diff.kind === "ready" ? (
              <ScrollView horizontal={false}>
                <DiffView diff={diff.diff} onShowAnyway={changes.showAnyway} />
              </ScrollView>
            ) : null}
          </View>
        </View>
      ) : null}
    </View>
  );
}
