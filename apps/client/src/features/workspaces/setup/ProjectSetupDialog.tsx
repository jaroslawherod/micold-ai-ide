// A project's setup command (#2061 M6a2): the command, saved on its daemon, and for each worktree its
// run state, Run and Stop, and the live output of its latest run. A failed run says so where the
// worktree is listed.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import {
  ApiError,
  type Location,
  type Project,
  type SetupRunState,
} from "@micold/protocol";
import { ApiProvider, useApi } from "../../../platform/api/ApiProvider";
import { AppButton } from "../../../ui/AppButton";
import { AppDialog, AppDialogScroll } from "../../../ui/AppDialog";
import { AppText } from "../../../ui/AppText";
import { AppTextField } from "../../../ui/AppTextField";
import { IntlProvider, useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { shape, spacing } from "../../../theme/tokens.generated";
import { errorKeyOf } from "../../../platform/api/errors";
import { locationTitle } from "../worktreeLabel";
import { useRequest } from "../../../platform/api/useRequest";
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
    <AppDialog
      visible
      onDismiss={onDismiss}
      title={t("setup.title", { project: project.name })}
      testID="project-setup-dialog"
      style={{ maxWidth: 640 }}
      actions={<AppButton testID="project-setup-close" label={t("common.close")} onPress={onDismiss} />}
    >
      <AppDialogScroll maxHeight={420}>
        {/* A dialog renders in the Paper portal, outside the app's providers: give the sections theirs again. */}
        <IntlProvider>
          <ApiProvider api={api}>
            <AppText role="caption">{t("setup.hint")}</AppText>
            <AppTextField
              label={t("setup.command")}
              mono
              value={draft}
              onChangeText={setDraft}
              multiline
              autoCapitalize="none"
              autoCorrect={false}
              disabled={busy || saved === undefined}
            />
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: spacing.sm,
              }}
            >
              <View style={{ flex: 1 }}>
                <AppText role="caption" tone="muted">
                  {saved === undefined ? "" : t(saved ? "setup.saved" : "setup.none")}
                </AppText>
              </View>
              <AppButton compact label={t("settings.save")} accessibilityLabel={t("setup.save")} disabled={busy || saved === undefined || unchanged} onPress={() => store(draft)} />
              <AppButton compact label={t("setup.clearAction")} accessibilityLabel={t("setup.clear")} disabled={busy || !saved} onPress={() => store(null)} />
            </View>
            {loadFailure ? (
              <AppText role="caption" tone="danger" accessibilityRole="alert">
                {t("settings.loadFailed", { reason: t(loadFailure) })}
              </AppText>
            ) : null}
            {failure ? (
              <AppText role="caption" tone="danger" accessibilityRole="alert">
                {t(failure)}
              </AppText>
            ) : null}
            {locations.map((location) => (
              <SetupLocation
                key={location.id}
                project={project}
                location={location}
                hasCommand={!!saved}
              />
            ))}
          </ApiProvider>
        </IntlProvider>
      </AppDialogScroll>
    </AppDialog>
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
  const title = locationTitle(location, t);
  const values = { location: title };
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
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText numberOfLines={1}>{title}</AppText>
        </View>
        <AppText testID={`setup-state-${location.id}`} role="caption" tone={state === "failed" ? "danger" : "muted"}>
          {state ? t(STATE_LABEL[state]) : t("setup.state.none")}
        </AppText>
        <AppButton
          compact
          label={t("setup.run")}
          disabled={busy || !live || !hasCommand || running}
          onPress={() =>
            run(
              () => orchestrator.runSetup(where),
              () => setShown(true),
            )
          }
          accessibilityLabel={t("setup.run.label", values)}
        />
        <AppButton
          compact
          label={t("setup.stop")}
          disabled={busy || !live || !running}
          onPress={() =>
            run(
              () => orchestrator.stopSetup(where),
              () => {},
            )
          }
          accessibilityLabel={t("setup.stop.label", values)}
        />
        <AppButton
          compact
          label={t(shown ? "setup.output.hide" : "setup.output.show")}
          onPress={() => setShown((s) => !s)}
          accessibilityLabel={t(
            shown ? "setup.output.hideLabel" : "setup.output.showLabel",
            values,
          )}
        />
      </View>
      {state === "failed" ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("setup.failed", values)}
        </AppText>
      ) : null}
      {view.connection === "disconnected" ? (
        <AppText role="caption">{t("setup.lost")}</AppText>
      ) : null}
      {view.connection === "refused" ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(
            view.refused
              ? errorKeyOf(new ApiError(view.refused.code, view.refused.reason))
              : "error.internal",
          )}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
      {shown ? (
        <View
          testID={`setup-output-${location.id}`}
          role="log"
          style={{
            backgroundColor: theme.colors.surfaceVariant,
            padding: spacing.sm,
            borderRadius: shape.small,
          }}
        >
          {view.dropped ? (
            <AppText role="caption" tone="muted">{t("setup.output.dropped")}</AppText>
          ) : null}
          {view.lines.length === 0 ? (
            <AppText role="caption">{t("setup.output.empty")}</AppText>
          ) : null}
          {view.lines.map((line, i) => (
            <AppText key={view.first + i} role="code" selectable>
              {line}
            </AppText>
          ))}
        </View>
      ) : null}
    </View>
  );
}
