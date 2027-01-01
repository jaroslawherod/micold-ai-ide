// The settings of one coordinator (#3247, FR-017), the desk's view `settings`: the approval before a merge,
// whether its workers fix failed checks unasked (#3072), and what it and new workers run on (#2811, #2992).
// Each is saved as it is changed; only the approval can ask first.
import React from "react";
import { View } from "react-native";
import type { Approval, CoordinatorChoicesWire, CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useApi } from "../../../platform/api/ApiProvider";
import { useKeptRequest } from "../../../platform/api/useKeptRequest";
import { useCallerRole, useMayChange } from "../../../platform/api/useMayChange";
import { useDraft } from "../../../platform/drafts";
import { COLUMN_WIDTH } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppCard, AppText, SettingOrigin, type OriginLink } from "../../../ui";
import { openHref } from "../../../platform/openHref";
import { projectSettingsHref } from "../../workspaces/openProjectSettings";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionChoicePickers } from "../../sessions/transcript/SessionChoicePickers";
import { AutoFixSwitch } from "../AutoFixSwitch";
import { projectLabel } from "../coordinatorCauseKey";
import { useSavedValue } from "../useSavedValue";
import { SettingControl } from "./SettingControl";
import { APPROVAL_NAMES, useApprovalSetting, type ApprovalChoice } from "./useApprovalSetting";

export function CoordinatorSettings({ coordinator: c }: { coordinator: CoordinatorView }) {
  return (
    <View testID="coordinator-settings" style={{ width: "100%", maxWidth: COLUMN_WIDTH, gap: spacing.lg }}>
      <ApprovalCard coordinator={c} />
      <AutoFixCard coordinator={c} />
      <ChoicesCards coordinator={c} />
    </View>
  );
}

function ApprovalCard({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const { orchestrator } = useApi();
  const isOwner = useCallerRole() === "owner";
  const mayChange = useMayChange();
  const boards = useSnapshot((s) => s.snapshot?.projectBoards);
  const projects = useSnapshot((s) => s.snapshot?.projects);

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
        ? t("coordinatorSettings.default", { value: t(APPROVAL_NAMES[own[0]!.value]) })
        : t("coordinatorSettings.default.perProject");
  const sourceOf = (installation: boolean) => t(installation ? "coordinatorSettings.source.installation" : "coordinatorSettings.source.project");
  const inherited = () => {
    if (own.every((p) => p.installation)) return t("coordinatorSettings.source.installation");
    return own.length === 1
      ? t("coordinatorSettings.source.projectNamed", { project: projectLabel(own[0]!.identity, projects) })
      : t("coordinatorSettings.source.projects");
  };
  const source =
    own.length === 0
      ? [t("coordinatorSettings.noProjects")]
      : stored
        ? [t("coordinatorSettings.source.coordinator")]
        : values.size === 1
          ? [inherited()]
          : own.map((p) => t("coordinatorSettings.source.of", { project: projectLabel(p.identity, projects), value: t(APPROVAL_NAMES[p.value]), source: sourceOf(p.installation) }));
  // Only an override links to its defaults: each project has its own.
  // A viewer's Settings page has neither default, so they get no link.
  const links: OriginLink[] = stored && mayChange
    ? own.map((p) => {
        const href = projectSettingsHref(p.identity);
        return { label: t("coordinatorSettings.seeDefaultIn", { project: projectLabel(p.identity, projects) }), href, onPress: () => openHref(href), testID: `coordinator-approval-default-link-${p.identity}` };
      })
    : [];

  const approval = useApprovalSetting({
    key: { scope: "coordinator-approval", id: c.id },
    stored,
    fallback,
    showReason: mayChange && !isOwner,
    preview: (value) => orchestrator.previewApproval({ kind: "coordinator", coordinator: c.id, value }),
    save: (value, confirm) => orchestrator.setCoordinatorSetting(c.id, { setting: "approval", value }, confirm),
  });
  return (
    <AppCard gap="sm">
      <AppText role="bodyStrong" accessibilityRole="header">
        {t("settings.project.approval.title")}
      </AppText>
      <SettingControl<ApprovalChoice> testID="coordinator-approval" label={t("settings.project.approval.title")} source={source} links={links} {...approval.control} />
      {approval.confirm}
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
      <SettingOrigin testID="coordinator-auto-fix-source" lines={[t(c.auto_fix === false ? "coordinatorSettings.autoFix.own" : "coordinatorSettings.source.installation")]} />
    </AppCard>
  );
}

const ALL_CHOICES_HREF = "/settings?section=coordinators";

/** What the coordinator and its new workers run on. One request for both cards: each save sends all four. */
function ChoicesCards({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const named = useSnapshot((s) => s.snapshot?.defaultModels);
  const { busy, failure, run } = useKeptRequest(`coordinator-choices:${c.id}`);
  const [sent, setSent] = useDraft<CoordinatorChoicesWire | null>(`asked:coordinator-choices:${c.id}`, null);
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
  const card = (testID: string, title: string, role: "coordinator" | "worker", model: "model" | "worker_model", effort: "effort" | "worker_effort") => (
    <AppCard gap="sm">
      <AppText role="bodyStrong" accessibilityRole="header">
        {title}
      </AppText>
      <SessionChoicePickers
        t={t}
        testID={testID}
        model={shown[model]}
        effort={shown[effort]}
        named={named?.[role]}
        onModel={(value) => change({ [model]: value })}
        onEffort={(value) => change({ [effort]: value })}
        disabled={busy || !mayChange}
      />
      <View>
        <SettingOrigin
          testID={`${testID}-model-source`}
          lines={[t(stored[model] ? "coordinatorSettings.model.coordinator" : "coordinatorSettings.model.default")]}
          links={stored[model] && mayChange ? [{ label: t(`coordinatorSettings.seeDefaultModel.${role}`), href: ALL_CHOICES_HREF, onPress: () => openHref(ALL_CHOICES_HREF), testID: `${testID}-model-default-link` }] : []}
        />
        <SettingOrigin testID={`${testID}-effort-source`} lines={[t(stored[effort] ? "coordinatorSettings.effort.coordinator" : "coordinatorSettings.effort.default")]} />
      </View>
    </AppCard>
  );
  return (
    <>
      {failure ? <AppBanner tone="error" testID="coordinator-settings-choices-failure" text={t("settings.saveFailed", { reason: t(failure) })} /> : null}
      {card("coordinator-settings-own", t("coordinatorSettings.thisCoordinator"), "coordinator", "model", "effort")}
      {card("coordinator-settings-worker", t("coordinatorSettings.newWorkers"), "worker", "worker_model", "worker_effort")}
    </>
  );
}
