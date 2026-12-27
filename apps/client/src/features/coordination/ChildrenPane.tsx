// A coordinator's children (#2778 M4, US3, FR-020..FR-024): one row each with its project chip and
// repository count, state, last activity and pull requests; needing the user first, then by last
// activity; finished rows greyed and collapsed. A row opens the child's transcript.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { Button, Chip, Text } from "react-native-paper";
import type { ChildRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { childStateKey, isFinished, shownChoice, sortChildren } from "./child";
import { effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";
import { projectLabel } from "./coordinatorCauseKey";
import { KeptPod, WorkerPodState } from "./WorkerPod";
import { isUsers } from "./worker";
import { PrChip, PrsList, findPr } from "./PrChip";

export interface ChildrenPaneProps {
  coordinator: string;
  onOpenChild(child: ChildRow): void;
  onOpenQuestion(requestId: string): void;
}

export function ChildrenPane({
  coordinator,
  onOpenChild,
  onOpenQuestion,
}: ChildrenPaneProps) {
  const t = useT();
  const children = useSnapshot((s) => s.snapshot?.children);
  const [showFinished, setShowFinished] = useState(false);
  const sorted = sortChildren(children ?? [], coordinator);
  const live = sorted.filter((c) => !isFinished(c));
  const finished = sorted.filter(isFinished);
  return (
    <View
      testID="coordinator-children"
      role="region"
      accessibilityLabel={t("coordinator.page.children")}
      style={{ gap: spacing.xs }}
    >
      <Text variant="titleMedium" role="heading" aria-level={2}>
        {t("coordinator.page.children")}
      </Text>
      {sorted.length === 0 ? (
        <Text variant="bodySmall" testID="children-empty">
          {t("child.childrenEmpty")}
        </Text>
      ) : null}
      <View
        testID="children-list"
        style={{ gap: spacing.xs }}
      >
        {live.map((c) => (
          <ChildLine
            key={c.unit}
            child={c}
            onOpen={onOpenChild}
            onOpenQuestion={onOpenQuestion}
          />
        ))}
        {finished.length > 0 ? (
          <Button
            mode="text"
            compact
            testID="children-finished-toggle"
            onPress={() => setShowFinished((v) => !v)}
            style={{ alignSelf: "flex-start" }}
          >
            {`${t("child.finished", { count: finished.length })} · ${t(showFinished ? "child.hideFinished" : "child.showFinished")}`}
          </Button>
        ) : null}
        {showFinished
          ? finished.map((c) => (
              <ChildLine
                key={c.unit}
                child={c}
                onOpen={onOpenChild}
                onOpenQuestion={onOpenQuestion}
              />
            ))
          : null}
      </View>
      <PrsList coordinator={coordinator} />
    </View>
  );
}

function ChildLine({
  child: c,
  onOpen,
  onOpenQuestion,
}: {
  child: ChildRow;
  onOpen(c: ChildRow): void;
  onOpenQuestion(id: string): void;
}) {
  const t = useT();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const prs = useSnapshot((s) => s.snapshot?.prs);
  const session = useSnapshot((s) => s.snapshot?.sessions.find((x) => x.id === c.session));
  const runsOn = session ? shownChoice(session) : null;
  const label = projectLabel(c.project, projects);
  const state = t(childStateKey(c.state));
  const time =
    c.last_activity > 0
      ? t("child.lastActivity", {
          time: new Date(c.last_activity * 1000).toLocaleTimeString(),
        })
      : t("child.noActivity");
  return (
    <View
      testID={`child-row-${c.unit}`}
      style={{
        gap: spacing.xs,
        paddingVertical: spacing.xs,
        opacity: isFinished(c) ? 0.6 : 1,
      }}
    >
      <Pressable
        accessibilityRole="link"
        accessibilityLabel={t("child.open", { project: label, state })}
        onPress={() => onOpen(c)}
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: spacing.sm,
        }}
      >
        <Chip
          compact
          style={{ maxWidth: "100%" }}
          testID={`child-project-${c.unit}`}
        >{`${label} · ${t("child.repositories", { count: c.workspace.length })}`}</Chip>
        <Text variant="labelMedium" testID={`child-state-${c.unit}`}>
          {state}
        </Text>
        {/* One without a pod says below when it was last active. */}
        {isUsers(c.pod) && c.pod.without_pod?.last_active ? null : <Text variant="bodySmall" testID={`child-time-${c.unit}`}>{time}</Text>}
        {c.ready_to_close ? (
          <Chip compact testID={`child-ready-${c.unit}`}>
            {t("child.readyToClose")}
          </Chip>
        ) : null}
      </Pressable>
      {runsOn ? (
        <Text variant="bodySmall" testID={`child-choices-${c.unit}`}>
          {t("child.choices", { model: modelLabel(t, runsOn.model), effort: effortLabel(t, runsOn.effort) })}
        </Text>
      ) : null}
      <WorkerPodState pod={c.pod} testID={`child-pod-${c.unit}`} />
      {isUsers(c.pod) ? <KeptPod unit={c.unit} pod={c.pod} project={label} /> : null}
      {c.prs.length > 0 ? (
        <View
          style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}
        >
          {c.prs.map((pr) => (
            <PrChip
              key={`${pr.repository}#${pr.number}`}
              testID={`child-pr-${c.unit}`}
              short="state"
              label={label}
              repository={pr.repository}
              number={pr.number}
              pr={findPr(prs, c.project, pr.repository, pr.number)}
            />
          ))}
        </View>
      ) : null}
      {c.state === "waiting_on_user" && c.question ? (
        <Button
          mode="text"
          compact
          testID={`child-question-${c.unit}`}
          onPress={() => onOpenQuestion(c.question!)}
          style={{ alignSelf: "flex-start" }}
        >
          {t("child.toQuestion")}
        </Button>
      ) : null}
    </View>
  );
}
