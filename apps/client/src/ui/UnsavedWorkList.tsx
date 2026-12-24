// The unsaved work of one worker (#2915 FR-018, FR-019): for each repository how many files, commits and
// stashes, their names, and how many more there are. What could not be read says why.
import React from "react";
import { View } from "react-native";
import { Text } from "react-native-paper";
import type { RepositoryUnsaved, UnsavedWork } from "@micold/protocol";
import type { MessageId } from "../i18n/catalog";
import { useT } from "../i18n/IntlProvider";
import { spacing } from "../theme/tokens.generated";

const UNREAD: Readonly<Record<string, MessageId>> = {
  offline: "coordinator.worker.unsaved.offline",
  not_supported: "coordinator.worker.unsaved.notSupported",
  timed_out: "coordinator.worker.unsaved.timedOut",
  git_failed: "coordinator.worker.unsaved.gitFailed",
};

export function UnsavedWorkList({ work, testID = "unsaved-work" }: { work: UnsavedWork; testID?: string }) {
  const t = useT();
  if (work.read !== "read") {
    return (
      <Text variant="bodySmall" testID={testID}>
        {t(work.why && Object.hasOwn(UNREAD, work.why) ? UNREAD[work.why]! : "coordinator.worker.unsaved.unread")}
      </Text>
    );
  }
  if (work.repositories.length === 0) {
    return (
      <Text variant="bodySmall" testID={testID}>
        {t("coordinator.worker.unsaved.none")}
      </Text>
    );
  }
  return (
    <View testID={testID} style={{ gap: spacing.sm }}>
      {work.repositories.map((r) => (
        <Repository key={r.label} repository={r} />
      ))}
    </View>
  );
}

function Repository({ repository: r }: { repository: RepositoryUnsaved }) {
  const t = useT();
  const counts = [
    r.files_total > 0 ? t("coordinator.worker.unsaved.files", { count: r.files_total }) : null,
    r.commits_total > 0 ? t("coordinator.worker.unsaved.commits", { count: r.commits_total }) : null,
    r.stashes_total > 0 ? t("coordinator.worker.unsaved.stashes", { count: r.stashes_total }) : null,
  ].filter((c) => c !== null);
  const names = [
    ...r.files.map((f) => t(f.state === "untracked" ? "coordinator.worker.unsaved.untracked" : "coordinator.worker.unsaved.changed", { path: f.path })),
    ...r.commits.map((c) => t("coordinator.worker.unsaved.commit", { hash: c.short_hash, subject: c.subject })),
    ...r.stashes.map((subject) => t("coordinator.worker.unsaved.stash", { subject })),
  ];
  const more = r.files_total + r.commits_total + r.stashes_total - names.length;
  return (
    <View style={{ gap: spacing.xs }}>
      <Text variant="labelMedium">{t("coordinator.worker.unsaved.repository", { repository: r.label, counts: counts.join(", ") })}</Text>
      <View role="list">
        {names.map((name, at) => (
          <Text key={at} role="listitem" variant="bodySmall" selectable>
            {name}
          </Text>
        ))}
        {more > 0 ? (
          <Text role="listitem" variant="bodySmall">
            {t("coordinator.worker.unsaved.more", { count: more })}
          </Text>
        ) : null}
      </View>
    </View>
  );
}
