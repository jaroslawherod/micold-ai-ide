// How fast the tasks of a coordinator move (#3247, FR-022 to FR-025): each value the coordinator's own, else
// each project's.
import React from "react";
import { View } from "react-native";
import type { CoordinatorView, ProjectBoard } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";
import { useT } from "../../../i18n/IntlProvider";
import { useApi } from "../../../platform/api/ApiProvider";
import { useMayChange } from "../../../platform/api/useMayChange";
import { spacing } from "../../../theme/tokens.generated";
import { AppCard, AppText } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { useSavedValue } from "../useSavedValue";
import { NumberSetting } from "./NumberSetting";
import { SettingControl } from "./SettingControl";
import { defaultOf } from "./standsFor";
import { useStandsFor, type ProjectValue } from "./useStandsFor";

const NUMBERS = [
  { name: "max_ci_bounces", label: "settings.project.kanban.maxCiBounces", min: 1, max: 20 },
  { name: "max_waiting_in_plan", label: "coordinatorSettings.pace.maxWaitingInPlan", min: 1, max: 100 },
  { name: "review_reminder_hours", label: "settings.project.kanban.reviewReminderHours", min: 1, max: 720 },
] as const satisfies readonly { name: keyof ProjectBoard["rules"]; label: MessageId; min: number; max: number }[];

/** The coordinator's projects with what each says itself about `name`. */
function useProjectValues(c: CoordinatorView, name: (typeof NUMBERS)[number]["name"] | "auto_start"): ProjectValue[] {
  const t = useT();
  const boards = useSnapshot((s) => s.snapshot?.projectBoards);
  return c.projects.flatMap((identity) => {
    const board = boards?.find((b) => b.project === identity);
    if (!board) return [];
    const value = board.rules[name];
    const shown = typeof value === "boolean" ? t(value ? "coordinatorSettings.pace.on" : "coordinatorSettings.pace.off") : String(value);
    return [{ identity, value: shown, installation: board.own.rules?.[name] == null }];
  });
}

export function PaceCard({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  return (
    <AppCard gap="sm">
      <AppText role="bodyStrong" accessibilityRole="header">
        {t("coordinatorSettings.pace.title")}
      </AppText>
      <View style={{ gap: spacing.lg }}>
        <AutoStartSetting coordinator={c} />
        {NUMBERS.map((setting) => (
          <PaceNumber key={setting.name} coordinator={c} setting={setting} />
        ))}
      </View>
    </AppCard>
  );
}

type AutoStartChoice = "default" | "on" | "off";

function AutoStartSetting({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const value = c.settings?.auto_start?.value;
  const stored: AutoStartChoice = value == null ? "default" : value ? "on" : "off";
  const saved = useSavedValue(`coordinator-pace-auto_start:${c.id}`, stored, (next) => orchestrator.setCoordinatorSetting(c.id, { setting: "auto_start", value: next === "default" ? null : next }));
  const { standsFor, source } = useStandsFor(useProjectValues(c, "auto_start"), stored !== "default");
  const label = t("coordinatorSettings.pace.autoStart");
  return (
    <View style={{ gap: spacing.xs }}>
      <AppText>{label}</AppText>
      <SettingControl<AutoStartChoice>
        testID="coordinator-auto_start"
        label={label}
        value={saved.shown}
        options={[
          { value: "default", label: defaultOf(t, standsFor) },
          { value: "on", label: t("coordinatorSettings.pace.on") },
          { value: "off", label: t("coordinatorSettings.pace.off") },
        ]}
        onChange={saved.change}
        source={source}
        disabled={saved.busy || !mayChange}
        {...(saved.failure ? { failure: t("settings.saveFailed", { reason: t(saved.failure) }) } : {})}
      />
    </View>
  );
}

function PaceNumber({ coordinator: c, setting: { name, label, min, max } }: { coordinator: CoordinatorView; setting: (typeof NUMBERS)[number] }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const stored = c.settings?.[name]?.value;
  const saved = useSavedValue(`coordinator-pace-${name}:${c.id}`, String(stored ?? ""), (next) => orchestrator.setCoordinatorSetting(c.id, { setting: name, value: next === "" ? null : Number(next) }));
  const { standsFor, source } = useStandsFor(useProjectValues(c, name), stored != null);
  return <NumberSetting testID={`coordinator-${name}`} t={t} label={t(label)} min={min} max={max} saved={saved} standsFor={standsFor} source={source} disabled={!mayChange} />;
}
