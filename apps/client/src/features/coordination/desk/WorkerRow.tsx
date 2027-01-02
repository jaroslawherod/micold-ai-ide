// A worker that waits for the user, in short (#2989 FR-010, #3524): title, state and pull requests. A row opens
// the worker's session. All the workers are in the Workers view (ChildrenPane.tsx).
import React from "react";
import { View } from "react-native";
import type { ChildRow, ChildState } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppListRow, StateMark } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { childShown, sortChildren } from "../child";
import { projectLabel } from "../coordinatorCauseKey";
import { findPr, PrChip } from "../PrChip";
import { isUsers } from "../worker";
import { workerTitle } from "./derive";
import { ReviewTaskButton, reviewTarget } from "../../review/ReviewTaskButton";
import { WorkerTokenMenu } from "../WorkerTokenMenu";

/** The coordinator's workers whose pod only the user can decide about: the ones no question stands for. */
export function useUsersWorkers(coordinator: string): ChildRow[] {
  const children = useSnapshot((s) => s.snapshot?.children);
  return sortChildren(children ?? [], coordinator).filter((c) => isUsers(c.pod));
}

export function WorkerRow({ worker: c, onOpen }: { worker: ChildRow; onOpen(): void }) {
  const t = useT();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const prs = useSnapshot((s) => s.snapshot?.prs);
  const reviewable = useSnapshot((s) => reviewTarget(s.snapshot, undefined, c.unit) !== null);
  const title = workerTitle(c, tasks, projects);
  // A pod that only the user can decide about waits for them, whatever its worker did last.
  const state: ChildState = isUsers(c.pod) ? "waiting_on_user" : c.state;
  const { word: key, ...mark } = childShown(c, tasks?.find((x) => x.unit === c.unit), state);
  const word = t(key);
  return (
    <View style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.xs }}>
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppListRow
            testID={`desk-worker-${c.unit}`}
            title={title}
            tooltip={title}
            accessibilityLabel={t("child.open", { name: title, state: word })}
            onPress={onOpen}
            meta={<StateMark {...mark} label={word} textTestID={`desk-worker-state-${c.unit}`} />}
          />
        </View>
        <WorkerTokenMenu worker={c} title={title} prefix="desk-worker" />
      </View>
      {c.prs.length > 0 || reviewable ? (
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs, paddingStart: spacing.sm }}>
        {c.prs.map((pr) => (
          <PrChip key={`${pr.repository}#${pr.number}`} short="ci" label={projectLabel(c.project, projects)} repository={pr.repository} number={pr.number} pr={findPr(prs, c.project, pr.repository, pr.number)} />
        ))}
        <ReviewTaskButton unit={c.unit} />
      </View>
      ) : null}
    </View>
  );
}
