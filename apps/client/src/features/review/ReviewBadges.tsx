// A worktree's pull request and issue badges (#2061 M4c2, FR-021): the PR's number and state, then
// its checks, review and a merge conflict when it has them, and its issue once that issue is closed.
// The full text is in the accessible label; colour is never the only sign.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { LocationReviewRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";

const CHECK_GLYPH = { pending: "◷", passing: "✓", failing: "✗" } as const;
const REVIEW_KEY = { approved: "review.review.approved", changes_requested: "review.review.changesRequested", review_required: "review.review.reviewRequired" } as const;

export function ReviewBadges({ review }: { review: LocationReviewRow }) {
  const t = useT();
  const theme = useTheme();
  const pr = review.pullRequest;
  const muted = { color: theme.colors.onSurfaceVariant };
  const bad = { color: theme.colors.error };
  if (!pr && !(review.issue && !review.issue.open)) return null;
  const details = pr
    ? [
        t(`review.state.${pr.state}`),
        pr.checks !== "none" ? t(`review.checks.${pr.checks}`) : null,
        pr.review !== "none" ? t(REVIEW_KEY[pr.review]) : null,
        pr.conflict ? t("review.conflict") : null,
      ].filter((d): d is string => d !== null)
    : [];
  return (
    <View testID="review-badges" style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm, paddingStart: spacing.sm }}>
      {pr ? (
        <Text testID="review-pr" variant="labelSmall" style={pr.checks === "failing" || pr.conflict ? bad : muted} accessibilityLabel={t("review.label", { number: pr.number, details: details.join(", "), title: pr.title })}>
          {`${pr.checks !== "none" ? `${CHECK_GLYPH[pr.checks]} ` : ""}${t("review.pr", { number: pr.number, details: details.join(", ") })}`}
        </Text>
      ) : null}
      {review.issue && !review.issue.open ? (
        <Text testID="review-issue" variant="labelSmall" style={muted}>
          {t("review.issueClosed", { number: review.issue.number })}
        </Text>
      ) : null}
    </View>
  );
}
