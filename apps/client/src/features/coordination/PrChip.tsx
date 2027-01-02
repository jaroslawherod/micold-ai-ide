// A child's pull request as the runtime's monitor sees it (#2778 M6, US11, FR-071, FR-079): number,
// repository, state and CI, read only. The chip opens the PR's GitHub page when the record has one;
// nothing here writes to GitHub. The pane lists every PR the coordinator watches, `watch_pr` ones too.
import React from "react";
import { Linking, View } from "react-native";
import type { PrRow } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppChip, AppText, CutText } from "../../ui";
import { ReviewTaskButton } from "../review/ReviewTaskButton";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { useOlder } from "./useOlder";
import { prLabel } from "./child";
import { projectLabel } from "./coordinatorCauseKey";

const STATE_KEY: Record<PrRow["state"], MessageId> = {
  open: "pr.state.open",
  merged: "pr.state.merged",
  closed: "pr.state.closed",
};

const CI_KEY: Record<PrRow["ci"], MessageId> = {
  none: "pr.ci.none",
  pending: "pr.ci.pending",
  passing: "pr.ci.passing",
  failing: "pr.ci.failing",
  unknown: "pr.ci.unknown",
};

const REASON_KEY: Record<NonNullable<PrRow["ci_reason"]>, MessageId> = {
  no_token: "pr.reason.noToken",
  no_access: "pr.reason.noAccess",
  token_refused: "pr.reason.tokenRefused",
  rate_limited: "pr.reason.rateLimited",
  unavailable: "pr.reason.unavailable",
};

/** The message of why a pull request could not be read. */
export const ciReasonKey = (reason: NonNullable<PrRow["ci_reason"]>): MessageId => REASON_KEY[reason] ?? "pr.reason.unavailable";

/** The monitor of `<project>/<repository>#<number>` in the snapshot, if any. */
export function findPr(
  prs: readonly PrRow[] | undefined,
  project: string,
  repository: string,
  number: number,
): PrRow | undefined {
  return prs?.find(
    (p) =>
      p.project === project &&
      p.repository === repository &&
      p.number === number,
  );
}

export interface PrChipProps {
  /** The project's label as the page shows it. */
  label: string;
  repository: string;
  number: number;
  /** The monitor's row; absent before the runtime registered one. */
  pr?: PrRow;
  /** Without the project and repository, which a row beside it names: the number and CI, or its state too.
   * So a narrow screen does not cut the CI; the accessible name stays whole. */
  short?: "ci" | "state";
  testID?: string;
}

/** `<label>/<repository> #<n> · <state> · CI <ci>`; a link to GitHub when the record has a url. */
export function PrChip({ label, repository, number, pr, short, testID }: PrChipProps) {
  const t = useT();
  const name = prLabel(label, repository, number);
  const ci = pr ? t(CI_KEY[pr.ci]) : t("pr.ci.unknown");
  const say = (named: string) =>
    pr
      ? t("pr.chip", { pr: named, state: t(STATE_KEY[pr.state]), ci })
      : t("pr.chipUnwatched", { pr: named, ci });
  const text = say(name);
  const url = pr?.url;
  return (
    // Its text is cut at the edge of a phone; the accessible name stays whole.
    <AppChip
      testID={testID}
      icon={url ? "open-in-new" : undefined}
      role={url ? "link" : "text"}
      accessibilityLabel={url ? t("pr.openOnGithub", { pr: text }) : text}
      onPress={url ? () => void Linking.openURL(url) : undefined}
      label={short === "ci" ? t("desk.pr", { number: String(number), ci }) : short ? say(`#${number}`) : text}
    />
  );
}

/** The coordinator's monitored PRs, read only (FR-071, FR-079). */
export function PrsList({ coordinator }: { coordinator: string }) {
  const t = useT();
  const prs = useSnapshot((s) => s.snapshot?.prs);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const olderPrs = useSnapshot((s) => s.snapshot?.coordinators?.find((c) => c.id === coordinator)?.older_prs ?? 0);
  const all = (prs ?? []).filter((p) => p.coordinator === coordinator);
  // The open ones, all of them; of the merged and closed, the recent ones.
  const over = useOlder(all.filter((p) => p.state !== "open").sort((a, b) => b.number - a.number), olderPrs, [coordinator], "prs-older");
  const mine = [...all.filter((p) => p.state === "open"), ...over.shown];
  if (mine.length === 0 && over.total === 0) return null;
  return (
    <View testID="coordinator-prs" style={{ gap: spacing.xs }}>
      <AppText role="bodyStrong" accessibilityRole="header" level={3}>
        {t("pr.title")}
      </AppText>
      {mine.map((p) => (
        <View key={p.key} style={{ gap: spacing.xs }}>
          <CutText role="caption" tone="muted">
            {`${projectLabel(p.project, projects)}/${p.repository}`}
          </CutText>
          <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs }}>
            <PrChip
              short="state"
              label={projectLabel(p.project, projects)}
              repository={p.repository}
              number={p.number}
              pr={p}
              testID={`pr-${p.repository}-${p.number}`}
            />
            {p.units?.length ? <ReviewTaskButton unit={p.units[p.units.length - 1]} /> : null}
          </View>
          {p.ci === "failing" && (p.failing_checks?.length ?? 0) > 0 ? (
            <AppText role="caption" tone="muted">
              {t("pr.failing", { checks: (p.failing_checks ?? []).join(", ") })}
            </AppText>
          ) : null}
          {p.ci === "unknown" && p.ci_reason ? (
            <AppText role="caption" tone="muted">{t(ciReasonKey(p.ci_reason))}</AppText>
          ) : null}
          {p.review === "changes_requested" ? (
            <AppText role="caption" tone="muted">{t("pr.review.changesRequested")}</AppText>
          ) : null}
        </View>
      ))}
      {over.control}
    </View>
  );
}
