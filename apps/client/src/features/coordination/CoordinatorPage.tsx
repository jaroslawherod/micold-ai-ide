// A coordinator's page (#2778 US1, US2, FR-004 to FR-006): its name, state and projects; header
// actions (Start or Start again, Edit projects, Remove) for who may change things, a read-only
// notice for a viewer; the chat, which is the coordinator's own session; and the Children and
// "Needs you" regions (M4): a child row opens its transcript with a way back; the
// four are tabs at every width (Chat, Kanban, Children, Needs you; #2890). Everything comes from the snapshot and its feed (FR-041).
import React, { useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, SegmentedButtons, Text, useTheme } from "react-native-paper";
import type { ChildRow, CoordinatorView, SessionId, WorkerLoss } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { UnsavedWorkList } from "../../ui/UnsavedWorkList";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { SessionContent } from "../sessions/SessionContent";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { BoardPane } from "./BoardPane";
import { ChatQuestions } from "./ChatQuestions";
import { ChildrenPane } from "./ChildrenPane";
import { InboxPane } from "./InboxPane";
import {
  composerState,
  coordinatorStateKey,
  projectLabel,
} from "./coordinatorCauseKey";
import { NewCoordinatorDialog } from "./NewCoordinatorDialog";
import { shownChoice } from "./child";
import { effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";
import { useCoordinatorTab, type CoordinatorTab } from "./useCoordinatorTab";

export function CoordinatorPage({
  id,
  onBack,
}: {
  id: string;
  onBack(): void;
}) {
  const t = useT();
  const coordinator = useSnapshot((s) =>
    s.snapshot?.coordinators?.find((c) => c.id === id),
  );
  const loaded = useSnapshot((s) => s.snapshot !== null);
  const theme = useTheme();
  // The route has no surface of its own: the page paints the theme's background, as the Settings
  // page does, so its text keeps its contrast in the dark scheme.
  return (
    // Not a scroll view: the chat is the scroll container of its tab, the other tabs scroll in their own (#2890).
    <View
      testID="coordinator-page"
      style={{ flex: 1, minHeight: 0, gap: spacing.md, padding: spacing.md, backgroundColor: theme.colors.background }}
    >
      <View style={{ flexDirection: "row" }}>
        <Button
          icon="arrow-left"
          onPress={onBack}
          accessibilityLabel={t("coordinator.page.back")}
        >
          {t("coordinator.page.back")}
        </Button>
      </View>
      {coordinator ? (
        <Coordinator key={coordinator.id} coordinator={coordinator} onRemoved={onBack} />
      ) : loaded ? (
        <Text variant="bodyMedium">{t("coordinator.page.notFound")}</Text>
      ) : null}
    </View>
  );
}

function Coordinator({
  coordinator: c,
  onRemoved,
}: {
  coordinator: CoordinatorView;
  onRemoved(): void;
}) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { busy, failure, run } = useRequest();
  const [dialog, setDialog] = useState<"edit" | "remove" | null>(null);
  // The workers that a confirmed removal would take work from (#2915 FR-020), and whether they changed since.
  const [loss, setLoss] = useState<{ workers: WorkerLoss[]; again: boolean } | null>(null);
  const [child, setChild] = useState<ChildRow | null>(null);
  const [focus, setFocus] = useState<string | undefined>(undefined);
  const [tab, setTab] = useCoordinatorTab(c.id);
  const openQuestion = (requestId: string) => {
    setFocus(requestId);
    setTab("inbox");
  };
  const composer = composerState(c.runtime);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const session = useSnapshot((s) =>
    c.runtime.session
      ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session)
      : undefined,
  );
  const own = shownChoice(session, c.choices);
  const workers = shownChoice(undefined, { model: c.choices?.worker_model, effort: c.choices?.worker_effort });
  if (child)
    return (
      <ChildTranscript
        child={child}
        coordinator={c.name}
        onBack={() => setChild(null)}
      />
    );
  return (
    <>
      <View style={{ gap: spacing.xs }}>
        <Text variant="headlineSmall" role="heading" aria-level={1}>
          {c.name}
        </Text>
        <Text variant="bodyMedium" testID="coordinator-state">
          {t("coordinator.page.state", {
            state: t(coordinatorStateKey(c.runtime.state)),
          })}
        </Text>
        <Text variant="bodySmall" testID="coordinator-projects">
          {c.projects
            .map((identity) => projectLabel(identity, projects))
            .join(", ")}
        </Text>
        <Text variant="bodySmall" testID="coordinator-choices">
          {t("coordinator.page.choices", { model: modelLabel(t, own.model), effort: effortLabel(t, own.effort) })}
        </Text>
        <Text variant="bodySmall" testID="coordinator-worker-choices-shown">
          {t("coordinator.page.workerChoices", { model: modelLabel(t, workers.model), effort: effortLabel(t, workers.effort) })}
        </Text>
      </View>
      {mayChange ? (
        <View
          testID="coordinator-actions"
          style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}
        >
          {composer.start ? (
            <Button
              mode="contained"
              disabled={busy}
              onPress={() =>
                run(
                  () => orchestrator.startCoordinatorSession(c.id),
                  () => {},
                )
              }
            >
              {t("coordinator.action.start")}
            </Button>
          ) : null}
          {composer.startAgain ? (
            <Button
              mode="contained"
              disabled={busy}
              onPress={() =>
                run(
                  () => orchestrator.startCoordinator(c.id),
                  () => {},
                )
              }
            >
              {t("coordinator.action.startAgain")}
            </Button>
          ) : null}
          <Button
            mode="outlined"
            disabled={busy}
            onPress={() => setDialog("edit")}
          >
            {t("coordinator.action.editProjects")}
          </Button>
          <Button
            mode="outlined"
            disabled={busy}
            onPress={() => (setLoss(null), setDialog("remove"))}
          >
            {t("coordinator.action.remove")}
          </Button>
        </View>
      ) : (
        <Text variant="bodySmall" testID="coordinator-read-only">
          {t("coordinator.page.readOnly")}
        </Text>
      )}
      {failure && dialog === null ? (
        <Text
          accessibilityRole="alert"
          variant="bodySmall"
          testID="coordinator-failure"
        >
          {t(failure)}
        </Text>
      ) : null}
      <SegmentedButtons
        value={tab}
        onValueChange={(v) => setTab(v as CoordinatorTab)}
        buttons={[
          { value: "chat", label: t("needsYou.tabs.chat"), testID: "coordinator-tab-chat" },
          { value: "kanban", label: t("coordinator.tabs.kanban"), testID: "coordinator-tab-kanban" },
          { value: "children", label: t("needsYou.tabs.children"), testID: "coordinator-tab-children" },
          { value: "inbox", label: t("needsYou.tabs.inbox"), testID: "coordinator-tab-inbox" },
        ]}
      />
      {tab === "chat" ? (
        <View
          testID="coordinator-chat"
          role="region"
          accessibilityLabel={c.name}
          style={{ gap: spacing.sm, flex: 1, minHeight: 0 }}
        >
          <ChatQuestions coordinator={c.id} />
          {composer.enabled && c.runtime.attempts > 0 ? (
            <Text variant="bodySmall" testID="coordinator-recovered">
              {t("coordinator.page.recovered")}
            </Text>
          ) : null}
          {composer.enabled && session ? (
            <SessionContent sessionId={session.id as SessionId} />
          ) : composer.reason ? (
            <Text variant="bodyMedium" testID="coordinator-composer-disabled">
              {t(composer.reason.id, {
                state: t(composer.reason.state),
                ...(composer.reason.cause
                  ? { cause: t(composer.reason.cause) }
                  : {}),
              })}
            </Text>
          ) : null}
        </View>
      ) : null}
      {tab !== "chat" ? (
        <ScrollView style={{ flex: 1, minHeight: 0 }} testID="coordinator-tab-body" contentContainerStyle={{ gap: spacing.md }}>
          {tab === "children" ? <ChildrenPane coordinator={c.id} onOpenChild={setChild} onOpenQuestion={openQuestion} /> : null}
          {tab === "inbox" ? <InboxPane coordinator={c.id} focus={focus} /> : null}
          {tab === "kanban" ? <BoardPane coordinator={c.id} projects={c.projects} onOpenChild={setChild} /> : null}
        </ScrollView>
      ) : null}
      {dialog === "edit" ? (
        <NewCoordinatorDialog
          editing={c}
          onDismiss={() => setDialog(null)}
          onDone={() => setDialog(null)}
        />
      ) : null}
      {dialog === "remove" ? (
        <ConfirmDialog
          title={c.name}
          body={loss ? t("coordinator.worker.removeBody", { name: c.name, count: loss.workers.length }) : t("coordinator.remove.confirm", { name: c.name })}
          notice={loss?.again ? t("coordinator.worker.changed") : null}
          confirmLabel={t(loss ? "coordinator.worker.removeConfirm" : "coordinator.remove.yes")}
          cancelLabel={t("coordinator.form.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          testID="coordinator-remove-dialog"
          onDismiss={() => setDialog(null)}
          onConfirm={() =>
            run(
              () => orchestrator.removeCoordinator(c.id, loss?.workers.map((w) => w.unit)),
              (answer) => (answer.outcome === "loss" ? setLoss({ workers: answer.workers, again: loss !== null }) : onRemoved()),
            )
          }
        >
          {loss?.workers.map((w) => (
            <View key={w.unit} testID={`remove-loss-${w.unit}`} style={{ gap: spacing.xs, paddingBottom: spacing.sm }}>
              <Text variant="titleSmall">{t("coordinator.worker.place", { project: projectLabel(w.project, projects), branch: w.branch })}</Text>
              {w.in_turn ? <Text variant="bodySmall">{t("coordinator.worker.inTurn")}</Text> : null}
              <UnsavedWorkList work={w.unsaved} testID={`remove-unsaved-${w.unit}`} />
            </View>
          ))}
        </ConfirmDialog>
      ) : null}
    </>
  );
}

/** A child's own transcript, with a way back to its coordinator (US3 s5). */
function ChildTranscript({
  child,
  coordinator,
  onBack,
}: {
  child: ChildRow;
  coordinator: string;
  onBack(): void;
}) {
  const t = useT();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const label = projectLabel(child.project, projects);
  return (
    <View
      testID="child-transcript"
      role="region"
      accessibilityLabel={t("child.transcript", { project: label })}
      style={{ gap: spacing.sm, flex: 1, minHeight: 0 }}
    >
      <View
        style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}
      >
        <Button icon="arrow-left" testID="child-back" onPress={onBack}>
          {t("child.backTo", { name: coordinator })}
        </Button>
        <Text variant="bodyMedium">{label}</Text>
      </View>
      {child.session ? (
        <SessionContent sessionId={child.session as SessionId} />
      ) : (
        <Text variant="bodySmall">{t("child.noSession")}</Text>
      )}
    </View>
  );
}
