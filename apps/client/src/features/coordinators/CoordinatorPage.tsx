// A coordinator's page (#2778 US1, US2, FR-004 to FR-006): its name, state and projects; header
// actions (Start or Start again, Edit projects, Remove) for who may change things, a read-only
// notice for a viewer; the chat, which is the coordinator's own session; and the Children and
// "Needs you" regions, empty until M4. Everything comes from the snapshot and its feed (FR-041).
import React, { useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { CoordinatorView, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useMayChange } from "../../api/useMayChange";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";
import { SessionContent } from "../session/SessionContent";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { composerState, coordinatorStateKey, projectLabel } from "./coordinatorCauseKey";
import { NewCoordinatorDialog } from "./NewCoordinatorDialog";

export function CoordinatorPage({ id, onBack }: { id: string; onBack(): void }) {
  const t = useT();
  const coordinator = useSnapshot((s) => s.snapshot?.coordinators?.find((c) => c.id === id));
  const loaded = useSnapshot((s) => s.snapshot !== null);
  const theme = useTheme();
  // The route has no surface of its own: the page paints the theme's background, as the Settings
  // page does, so its text keeps its contrast in the dark scheme.
  return (
    <ScrollView testID="coordinator-page" style={{ flex: 1, backgroundColor: theme.colors.background }} contentContainerStyle={{ gap: spacing.md, padding: spacing.md }}>
      <View style={{ flexDirection: "row" }}>
        <Button icon="arrow-left" onPress={onBack} accessibilityLabel={t("coordinator.page.back")}>
          {t("coordinator.page.back")}
        </Button>
      </View>
      {coordinator ? <Coordinator coordinator={coordinator} onRemoved={onBack} /> : loaded ? <Text variant="bodyMedium">{t("coordinator.page.notFound")}</Text> : null}
    </ScrollView>
  );
}

function Coordinator({ coordinator: c, onRemoved }: { coordinator: CoordinatorView; onRemoved(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { busy, failure, run } = useRequest();
  const [dialog, setDialog] = useState<"edit" | "remove" | null>(null);
  const composer = composerState(c.runtime);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const session = useSnapshot((s) => (c.runtime.session ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  return (
    <>
      <View style={{ gap: spacing.xs }}>
        <Text variant="headlineSmall" role="heading" aria-level={1}>
          {c.name}
        </Text>
        <Text variant="bodyMedium" testID="coordinator-state">
          {t("coordinator.page.state", { state: t(coordinatorStateKey(c.runtime.state)) })}
        </Text>
        <Text variant="bodySmall" testID="coordinator-projects">
          {c.projects.map((identity) => projectLabel(identity, projects)).join(", ")}
        </Text>
      </View>
      {mayChange ? (
        <View testID="coordinator-actions" style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
          {composer.start ? (
            <Button mode="contained" disabled={busy} onPress={() => run(() => orchestrator.startCoordinatorSession(c.id), () => {})}>
              {t("coordinator.action.start")}
            </Button>
          ) : null}
          {composer.startAgain ? (
            <Button mode="contained" disabled={busy} onPress={() => run(() => orchestrator.startCoordinator(c.id), () => {})}>
              {t("coordinator.action.startAgain")}
            </Button>
          ) : null}
          <Button mode="outlined" disabled={busy} onPress={() => setDialog("edit")}>
            {t("coordinator.action.editProjects")}
          </Button>
          <Button mode="outlined" disabled={busy} onPress={() => setDialog("remove")}>
            {t("coordinator.action.remove")}
          </Button>
        </View>
      ) : (
        <Text variant="bodySmall" testID="coordinator-read-only">
          {t("coordinator.page.readOnly")}
        </Text>
      )}
      {failure && dialog === null ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID="coordinator-failure">
          {t(failure)}
        </Text>
      ) : null}
      <View testID="coordinator-chat" role="region" accessibilityLabel={c.name} style={{ gap: spacing.sm, minHeight: 320 }}>
        {composer.enabled && c.runtime.attempts > 0 ? (
          <Text variant="bodySmall" testID="coordinator-recovered">
            {t("coordinator.page.recovered")}
          </Text>
        ) : null}
        {composer.enabled && session ? (
          <SessionContent sessionId={session.id as SessionId} />
        ) : composer.reason ? (
          <Text variant="bodyMedium" testID="coordinator-composer-disabled">
            {t(composer.reason.id, { state: t(composer.reason.state), ...(composer.reason.cause ? { cause: t(composer.reason.cause) } : {}) })}
          </Text>
        ) : null}
      </View>
      <View testID="coordinator-children" role="region" accessibilityLabel={t("coordinator.page.children")} style={{ gap: spacing.xs }}>
        <Text variant="titleMedium" role="heading" aria-level={2}>
          {t("coordinator.page.children")}
        </Text>
        <Text variant="bodySmall">{t("coordinator.page.childrenEmpty")}</Text>
      </View>
      <View testID="coordinator-needs-you" role="region" accessibilityLabel={t("coordinator.page.needsYou")} style={{ gap: spacing.xs }}>
        <Text variant="titleMedium" role="heading" aria-level={2}>
          {t("coordinator.page.needsYou")}
        </Text>
        <Text variant="bodySmall">{t("coordinator.page.needsYouEmpty")}</Text>
      </View>
      {dialog === "edit" ? <NewCoordinatorDialog editing={c} onDismiss={() => setDialog(null)} onDone={() => setDialog(null)} /> : null}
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
          onConfirm={() => run(() => orchestrator.removeCoordinator(c.id), onRemoved)}
        />
      ) : null}
    </>
  );
}

