// A coordinator's page (#2778 US1, US2, FR-004 to FR-006): its name, state and projects; header
// actions (Start or Start again, Edit projects, Remove) for who may change things, a read-only
// notice for a viewer; the chat, which is the coordinator's own session; and the Children and
// "Needs you" regions (M4): a child row opens its transcript with a way back; on a phone width the
// four are tabs (the board, #2814, the fourth). Everything comes from the snapshot and its feed (FR-041).
import React, { useState } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { Button, SegmentedButtons, Text, useTheme } from "react-native-paper";
import type { ChildRow, CoordinatorView, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useMayChange } from "../../api/useMayChange";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";
import { SessionContent } from "../session/SessionContent";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { BoardPane } from "./BoardPane";
import { ChildrenPane } from "./ChildrenPane";
import { InboxPane } from "./InboxPane";
import {
  composerState,
  coordinatorStateKey,
  projectLabel,
} from "./coordinatorCauseKey";
import { NewCoordinatorDialog } from "./NewCoordinatorDialog";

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
    <ScrollView
      testID="coordinator-page"
      style={{ flex: 1, backgroundColor: theme.colors.background }}
      contentContainerStyle={{ gap: spacing.md, padding: spacing.md }}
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
        <Coordinator coordinator={coordinator} onRemoved={onBack} />
      ) : loaded ? (
        <Text variant="bodyMedium">{t("coordinator.page.notFound")}</Text>
      ) : null}
    </ScrollView>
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
  const [child, setChild] = useState<ChildRow | null>(null);
  const [focus, setFocus] = useState<string | undefined>(undefined);
  const phone = useWindowDimensions().width < 600;
  const [tab, setTab] = useState<"chat" | "children" | "inbox" | "board">("chat");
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
            onPress={() => setDialog("remove")}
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
      {phone ? (
        <SegmentedButtons
          value={tab}
          onValueChange={(v) => setTab(v as typeof tab)}
          buttons={[
            {
              value: "chat",
              label: t("needsYou.tabs.chat"),
              testID: "coordinator-tab-chat",
            },
            {
              value: "children",
              label: t("needsYou.tabs.children"),
              testID: "coordinator-tab-children",
            },
            {
              value: "inbox",
              label: t("needsYou.tabs.inbox"),
              testID: "coordinator-tab-inbox",
            },
            {
              value: "board",
              label: t("needsYou.tabs.board"),
              testID: "coordinator-tab-board",
            },
          ]}
        />
      ) : null}
      {!phone || tab === "chat" ? (
        <View
          testID="coordinator-chat"
          role="region"
          accessibilityLabel={c.name}
          style={{ gap: spacing.sm, minHeight: 320 }}
        >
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
      {!phone || tab === "children" ? (
        <ChildrenPane
          coordinator={c.id}
          onOpenChild={setChild}
          onOpenQuestion={openQuestion}
        />
      ) : null}
      {!phone || tab === "inbox" ? (
        <InboxPane coordinator={c.id} focus={focus} />
      ) : null}
      {!phone || tab === "board" ? (
        <BoardPane
          coordinator={c.id}
          projects={c.projects}
          onOpenChild={setChild}
        />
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
          body={t("coordinator.remove.confirm", { name: c.name })}
          confirmLabel={t("coordinator.remove.yes")}
          cancelLabel={t("coordinator.form.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          testID="coordinator-remove-dialog"
          onDismiss={() => setDialog(null)}
          onConfirm={() =>
            run(() => orchestrator.removeCoordinator(c.id), onRemoved)
          }
        />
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
      style={{ gap: spacing.sm, minHeight: 320 }}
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
