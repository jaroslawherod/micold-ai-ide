// The coordinator's workers in short (#2989 FR-010): title, state and pull requests, those needing the user
// first, finished ones folded. A row opens the worker's session.
import React, { useState } from "react";
import { View } from "react-native";
import type { ChildRow, ChildState } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppListRow, EmptyState, StateMark } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { childShown, isFinished, sortChildren } from "../child";
import { projectLabel } from "../coordinatorCauseKey";
import { findPr, PrChip } from "../PrChip";
import { isUsers } from "../worker";
import { workerTitle } from "./derive";
import { Section } from "./Section";
import { ReviewTaskButton, reviewTarget } from "../../review/ReviewTaskButton";
import { WorkerTokenMenu } from "../WorkerTokenMenu";

export function WorkerList({ coordinator, onOpen }: { coordinator: string; onOpen(unit: string): void }) {
  const t = useT();
  const children = useSnapshot((s) => s.snapshot?.children);
  const [unfolded, setUnfolded] = useState(false);
  const sorted = sortChildren(children ?? [], coordinator);
  const finished = sorted.filter(isFinished).length;
  const shown = unfolded ? sorted : sorted.filter((c) => !isFinished(c));
  return (
    <Section title={t("coordinator.page.children")} testID="desk-workers">
      {sorted.length === 0 ? (
        <EmptyState testID="desk-workers-empty" icon="account-group-outline" title={t("child.childrenEmpty")} text={t("child.childrenEmptyHint")} />
      ) : null}
      {shown.map((c) => (
        <Worker key={c.unit} worker={c} onOpen={() => onOpen(c.unit)} />
      ))}
      {finished > 0 ? (
        <View style={{ alignItems: "flex-start" }}>
          <AppButton testID="desk-workers-finished" label={`${t("child.finished", { count: finished })} · ${t(unfolded ? "child.hideFinished" : "child.showFinished")}`} onPress={() => setUnfolded((v) => !v)} />
        </View>
      ) : null}
    </Section>
  );
}

function Worker({ worker: c, onOpen }: { worker: ChildRow; onOpen(): void }) {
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
