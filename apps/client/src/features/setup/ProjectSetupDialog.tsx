// A project's setup command (#2061 M6a2): the command, saved on its daemon, and for each worktree its
// run state, Run and Stop, and the live output of its latest run. A failed run says so where the
// worktree is listed.
import React, { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import {
  Button,
  Dialog,
  Portal,
  Text,
  TextInput,
  useTheme,
} from "react-native-paper";
import {
  ApiError,
  type Location,
  type Project,
  type SetupRunState,
} from "@micold/protocol";
import { ApiProvider, useApi } from "../../api/ApiProvider";
import { IntlProvider, useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { monoFamily } from "../../platform/fonts";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";
import { useRequest } from "../projects/useRequest";
import { useSetupRun } from "./useSetupRun";

const STATE_LABEL: Record<SetupRunState, MessageId> = {
  running: "setup.state.running",
  succeeded: "setup.state.succeeded",
  failed: "setup.state.failed",
  stopped: "setup.state.stopped",
  interrupted: "setup.state.interrupted",
};

export function ProjectSetupDialog({
  project,
  locations,
  onDismiss,
}: {
  project: Project;
  locations: Location[];
  onDismiss(): void;
}) {
  const t = useT();
  const api = useApi();
  const { orchestrator } = api;
  const [saved, setSaved] = useState<string | null | undefined>();
  const [draft, setDraft] = useState("");
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const { busy, failure, run } = useRequest();
  useEffect(() => {
    let current = true;
    orchestrator.getProjectSetup(project.daemonId, project.id).then(
      (command) => {
        if (!current) return;
        setSaved(command);
        setDraft(command ?? "");
      },
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, project.daemonId, project.id]);
  const store = (command: string | null) =>
    run(
      () => orchestrator.setProjectSetup(project.daemonId, project.id, command),
      (kept) => {
        setSaved(kept);
        setDraft(kept ?? "");
      },
    );
  const unchanged = draft.trim() === (saved ?? "");
  return (
    <Portal>
      <Dialog
        visible
        onDismiss={onDismiss}
        testID="project-setup-dialog"
        style={{ width: "100%", maxWidth: 640, alignSelf: "center" }}
      >
        <Dialog.Title>
          {t("setup.title", { project: project.name })}
        </Dialog.Title>
        <Dialog.ScrollArea>
          {/* A dialog renders in the Paper portal, outside the app's providers: give the sections theirs again. */}
          <IntlProvider>
            <ApiProvider api={api}>
              <ScrollView>
                <View style={{ gap: spacing.sm, paddingVertical: spacing.sm }}>
                  <Text variant="bodySmall">{t("setup.hint")}</Text>
                  <TextInput
                    label={t("setup.command")}
                    accessibilityLabel={t("setup.command")}
                    value={draft}
                    onChangeText={setDraft}
                    multiline
                    autoCapitalize="none"
                    autoCorrect={false}
                    disabled={busy || saved === undefined}
                    style={{ fontFamily: monoFamily }}
                  />
                  <View
                    style={{
                      flexDirection: "row",
                      alignItems: "center",
                      gap: spacing.sm,
                    }}
                  >
                    <Text variant="labelSmall" style={{ flex: 1 }}>
                      {saved === undefined
                        ? ""
                        : t(saved ? "setup.saved" : "setup.none")}
                    </Text>
                    <Button
                      compact
                      disabled={busy || saved === undefined || unchanged}
                      onPress={() => store(draft)}
                      accessibilityLabel={t("setup.save")}
                    >
                      {t("settings.save")}
                    </Button>
                    <Button
                      compact
                      disabled={busy || !saved}
                      onPress={() => store(null)}
                      accessibilityLabel={t("setup.clear")}
                    >
                      {t("setup.clearAction")}
                    </Button>
                  </View>
                  {loadFailure ? (
                    <Text accessibilityRole="alert" variant="bodySmall">
                      {t("settings.loadFailed", { reason: t(loadFailure) })}
                    </Text>
                  ) : null}
                  {failure ? (
                    <Text accessibilityRole="alert" variant="bodySmall">
                      {t(failure)}
                    </Text>
                  ) : null}
                  {locations.map((location) => (
                    <SetupLocation
                      key={location.id}
                      project={project}
                      location={location}
                      hasCommand={!!saved}
                    />
                  ))}
                </View>
              </ScrollView>
            </ApiProvider>
          </IntlProvider>
        </Dialog.ScrollArea>
        <Dialog.Actions>
          <Button
            testID="project-setup-close"
            onPress={onDismiss}
            accessibilityLabel={t("common.close")}
          >
            {t("common.close")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}

function SetupLocation({
  project,
  location,
  hasCommand,
}: {
  project: Project;
  location: Location;
  hasCommand: boolean;
}) {
  const t = useT();
  const theme = useTheme();
  const { orchestrator } = useApi();
  const where = {
    daemon: project.daemonId,
    project: project.id,
    location: location.id,
  };
  const view = useSetupRun(where);
  const [shown, setShown] = useState(false);
  const { busy, failure, run } = useRequest();
  const state = view.run?.state;
  const running = state === "running";
  const live = view.connection === "live";
  const values = { location: location.name };
  return (
    <View testID={`setup-location-${location.id}`} style={{ gap: spacing.xs }}>
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: spacing.xs,
          flexWrap: "wrap",
        }}
      >
        <Text
          variant="bodyMedium"
          numberOfLines={1}
          style={{ flex: 1, minWidth: 0 }}
        >
          {location.name}
        </Text>
        <Text
          testID={`setup-state-${location.id}`}
          variant="labelSmall"
          style={{
            color:
              state === "failed"
                ? theme.colors.error
                : theme.colors.onSurfaceVariant,
          }}
        >
          {state ? t(STATE_LABEL[state]) : t("setup.state.none")}
        </Text>
        <Button
          compact
          disabled={busy || !live || !hasCommand || running}
          onPress={() =>
            run(
              () => orchestrator.runSetup(where),
              () => setShown(true),
            )
          }
          accessibilityLabel={t("setup.run.label", values)}
        >
          {t("setup.run")}
        </Button>
        <Button
          compact
          disabled={busy || !live || !running}
          onPress={() =>
            run(
              () => orchestrator.stopSetup(where),
              () => {},
            )
          }
          accessibilityLabel={t("setup.stop.label", values)}
        >
          {t("setup.stop")}
        </Button>
        <Button
          compact
          onPress={() => setShown((s) => !s)}
          accessibilityLabel={t(
            shown ? "setup.output.hideLabel" : "setup.output.showLabel",
            values,
          )}
        >
          {t(shown ? "setup.output.hide" : "setup.output.show")}
        </Button>
      </View>
      {state === "failed" ? (
        <Text
          accessibilityRole="alert"
          variant="bodySmall"
          style={{ color: theme.colors.error }}
        >
          {t("setup.failed", values)}
        </Text>
      ) : null}
      {view.connection === "disconnected" ? (
        <Text variant="bodySmall">{t("setup.lost")}</Text>
      ) : null}
      {view.connection === "refused" ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(
            view.refused
              ? errorKeyOf(new ApiError(view.refused.code, view.refused.reason))
              : "error.internal",
          )}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
      {shown ? (
        <View
          testID={`setup-output-${location.id}`}
          role="log"
          style={{
            backgroundColor: theme.colors.surfaceVariant,
            padding: spacing.sm,
            borderRadius: 4,
          }}
        >
          {view.dropped ? (
            <Text variant="labelSmall">{t("setup.output.dropped")}</Text>
          ) : null}
          {view.lines.length === 0 ? (
            <Text variant="bodySmall">{t("setup.output.empty")}</Text>
          ) : null}
          {view.lines.map((line, i) => (
            <Text
              key={view.first + i}
              variant="bodySmall"
              selectable
              style={{ fontFamily: monoFamily }}
            >
              {line}
            </Text>
          ))}
        </View>
      ) : null}
    </View>
  );
}
