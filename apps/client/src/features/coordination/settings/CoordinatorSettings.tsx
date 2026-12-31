// The settings of one coordinator (#3247, FR-017), the desk's view `settings`: the approval before a merge,
// whether its workers fix failed checks unasked (#3072) and what new workers run on (#2811, #2992). Each is
// saved as it is changed; only the approval can ask first.
import React from "react";
import { View } from "react-native";
import type { Approval, ApprovalPreview, CoordinatorChoicesWire, CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useApi } from "../../../platform/api/ApiProvider";
import { useKeptRequest } from "../../../platform/api/useKeptRequest";
import { useCallerRole, useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { useDraft } from "../../../platform/drafts";
import { COLUMN_WIDTH } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppCard, AppText } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionChoicePickers } from "../../sessions/transcript/SessionChoicePickers";
import { AutoFixSwitch } from "../AutoFixSwitch";
import { projectLabel } from "../coordinatorCauseKey";
import { useSavedValue } from "../useSavedValue";
import { ApprovalConfirm, confirmationOf } from "./ApprovalConfirm";
import { SettingControl } from "./SettingControl";

export function CoordinatorSettings({ coordinator: c }: { coordinator: CoordinatorView }) {
  return (
    <View testID="coordinator-settings" style={{ width: "100%", maxWidth: COLUMN_WIDTH, gap: spacing.lg }}>
      <ApprovalCard coordinator={c} />
      <AutoFixCard coordinator={c} />
      <WorkersCard coordinator={c} />
    </View>
  );
}

type ApprovalChoice = Approval | "default";

const NAMES = { required: "coordinatorSettings.approval.required", not_required: "coordinatorSettings.approval.notRequired" } as const;

interface Asked {
  value: Approval | null;
  preview: ApprovalPreview;
  outdated: boolean;
}

function ApprovalCard({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const { orchestrator } = useApi();
  const isOwner = useCallerRole() === "owner";
  const mayChange = useMayChange();
  const boards = useSnapshot((s) => s.snapshot?.projectBoards);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const check = useKeptRequest(`coordinator-approval-check:${c.id}`);
  const save = useKeptRequest(`coordinator-approval:${c.id}`);
  const [sent, setSent] = useDraft<ApprovalChoice | null>(`asked:coordinator-approval:${c.id}`, null);
  const [asked, setAsked] = useChangingState<Asked | null>(null);

  const stored = c.settings?.approval.value ?? null;
  // What "Default" stands for is each project's own value, whatever the coordinator says now.
  const own = c.projects.map((identity) => {
    const board = boards?.find((b) => b.project === identity);
    const value: Approval = board?.require_approval === false ? "not_required" : "required";
    const installation = c.settings?.approval.projects.find((p) => p.project === identity)?.source.level === "installation";
    return { identity, value, installation };
  });
  const values = new Set(own.map((p) => p.value));
  const fallback =
    values.size === 0
      ? t("coordinatorSettings.default.none")
      : values.size === 1
        ? t("coordinatorSettings.default", { value: t(NAMES[own[0]!.value]) })
        : t("coordinatorSettings.default.perProject");
  const sourceOf = (installation: boolean) => t(installation ? "coordinatorSettings.source.installation" : "coordinatorSettings.source.project");
  const source =
    own.length === 0
      ? [t("coordinatorSettings.noProjects")]
      : stored
        ? [t("coordinatorSettings.source.coordinator")]
        : values.size === 1
          ? [sourceOf(own.every((p) => p.installation))]
          : own.map((p) => t("coordinatorSettings.source.of", { project: projectLabel(p.identity, projects), value: t(NAMES[p.value]), source: sourceOf(p.installation) }));

  const send = (value: Approval | null, preview?: ApprovalPreview) => {
    setSent(value ?? "default");
    save.run(
      () => orchestrator.setCoordinatorSetting(c.id, { setting: "approval", value }, preview && confirmationOf(preview)),
      (result) => setAsked(result.outcome === "saved" ? null : { value, preview: result.preview, outdated: true }),
    );
  };
  const choose = (choice: ApprovalChoice) => {
    const value = choice === "default" ? null : choice;
    if (check.busy || save.busy || value === stored) return;
    save.clear();
    check.run(
      () => orchestrator.previewApproval({ kind: "coordinator", coordinator: c.id, value }),
      (preview) => (preview.needs_confirm ? setAsked({ value, preview, outdated: false }) : send(value)),
    );
  };
  const failed = save.failure ?? check.failure;
  // While the dialog is open nothing is saved yet, so the control shows what is stored.
  const shown = save.busy && !asked && sent ? sent : (stored ?? "default");
  return (
    <AppCard gap="sm">
      <AppText role="bodyStrong" accessibilityRole="header">
        {t("settings.project.approval.title")}
      </AppText>
      <SettingControl<ApprovalChoice>
        testID="coordinator-approval"
        label={t("settings.project.approval.title")}
        value={shown}
        options={[
          { value: "default", label: fallback },
          { value: "required", label: t(NAMES.required) },
          { value: "not_required", label: t(NAMES.not_required) },
        ]}
        onChange={choose}
        source={source}
        disabled={!isOwner || save.busy}
        {...(mayChange && !isOwner ? { reason: t("refusal.coordinator.ownerOnly") } : {})}
        {...(check.busy ? { loading: t("coordinatorSettings.checking") } : {})}
        {...(failed && !asked ? { failure: t(save.failure ? "settings.saveFailed" : "coordinatorSettings.checkFailed", { reason: t(failed) }) } : {})}
      />
      {asked && isOwner ? (
        <ApprovalConfirm
          preview={asked.preview}
          outdated={asked.outdated}
          busy={save.busy}
          failure={save.failure ? t("settings.saveFailed", { reason: t(save.failure) }) : null}
          onConfirm={() => send(asked.value, asked.preview)}
          onDismiss={() => {
            save.clear();
            setAsked(null);
          }}
        />
      ) : null}
    </AppCard>
  );
}

function AutoFixCard({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const autoFix = useSavedValue(`coordinator-auto-fix:${c.id}`, c.auto_fix ?? true, (on) => orchestrator.setCoordinatorAutoFix(c.id, on));
  return (
    <AppCard gap="sm">
      <AutoFixSwitch
        label={t("coordinator.autoFix.label")}
        hint={t("coordinator.autoFix.hint")}
        value={autoFix.shown}
        disabled={autoFix.busy || !mayChange}
        {...(autoFix.failure ? { failure: t("settings.saveFailed", { reason: t(autoFix.failure) }) } : {})}
        onChange={autoFix.change}
      />
      <AppText role="caption" tone="muted" testID="coordinator-auto-fix-source">
        {t(c.auto_fix === false ? "coordinatorSettings.source.coordinator" : "coordinatorSettings.source.installation")}
      </AppText>
    </AppCard>
  );
}

function WorkersCard({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const named = useSnapshot((s) => s.snapshot?.defaultModels?.worker);
  const { busy, failure, run } = useKeptRequest(`coordinator-worker-choices:${c.id}`);
  const [sent, setSent] = useDraft<CoordinatorChoicesWire | null>(`asked:coordinator-worker-choices:${c.id}`, null);
  const stored: CoordinatorChoicesWire = {
    model: c.choices?.model ?? null,
    effort: c.choices?.effort ?? null,
    worker_model: c.choices?.worker_model ?? null,
    worker_effort: c.choices?.worker_effort ?? null,
  };
  const shown = busy && sent ? sent : stored;
  const change = (next: Partial<CoordinatorChoicesWire>) => {
    if (busy) return;
    const choices = { ...stored, ...next };
    setSent(choices);
    run(
      () => orchestrator.setCoordinatorChoices(c.id, choices),
      () => {},
    );
  };
  return (
    <AppCard gap="sm">
      <AppText>{t("coordinatorSettings.newWorkers")}</AppText>
      {failure ? <AppBanner tone="error" testID="coordinator-settings-worker-failure" text={t("settings.saveFailed", { reason: t(failure) })} /> : null}
      <SessionChoicePickers
        t={t}
        testID="coordinator-settings-worker"
        model={shown.worker_model}
        effort={shown.worker_effort}
        named={named}
        onModel={(worker_model) => change({ worker_model })}
        onEffort={(worker_effort) => change({ worker_effort })}
        disabled={busy || !mayChange}
      />
      <View>
        <AppText role="caption" tone="muted" testID="coordinator-settings-worker-model-source">
          {t(stored.worker_model ? "coordinatorSettings.model.coordinator" : "coordinatorSettings.model.default")}
        </AppText>
        <AppText role="caption" tone="muted" testID="coordinator-settings-worker-effort-source">
          {t(stored.worker_effort ? "coordinatorSettings.effort.coordinator" : "coordinatorSettings.effort.default")}
        </AppText>
      </View>
    </AppCard>
  );
}
