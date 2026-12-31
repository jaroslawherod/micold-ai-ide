// A project's own limits and rules of its board (#2814 US6, FR-012): each field is the project's own
// value, or empty for the installation's default, which the text under it names. The values that hold
// come through the feed (`projectBoards`), so a change shows in every window. The orchestrator checks
// the ranges too and refuses `invalid_kanban`.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { ApprovalPreview, KanbanOverride, ProjectBoard, RegistryProjectEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useCallerRole, useChangingState } from "../../platform/api/useMayChange";
import { useRequest } from "../../platform/api/useRequest";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { SelectField } from "../../ui/SelectField";
import { AppButton, AppText, AppTextField } from "../../ui";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { useGroupSave } from "../workspaces/useGroupSave";
import { FIELD_MIN } from "./settings/NumberSetting";

/** The whole-number fields, with their ranges (data-model.md, *Kanban configuration*). */
const NUMBERS = [
  { table: "limits", name: "plan", label: "settings.project.kanban.plan", min: 1, max: 100 },
  { table: "limits", name: "implement", label: "settings.project.kanban.implement", min: 1, max: 100 },
  { table: "limits", name: "ci", label: "settings.project.kanban.ci", min: 1, max: 100 },
  { table: "limits", name: "review_ship", label: "settings.project.kanban.reviewShip", min: 1, max: 100 },
  { table: "rules", name: "return_overflow", label: "settings.project.kanban.returnOverflow", min: 0, max: 10 },
  { table: "rules", name: "max_ci_bounces", label: "settings.project.kanban.maxCiBounces", min: 1, max: 20 },
  { table: "rules", name: "review_reminder_hours", label: "settings.project.kanban.reviewReminderHours", min: 1, max: 720 },
] as const satisfies readonly { table: "limits" | "rules"; name: string; label: MessageId; min: number; max: number }[];

/** What a project's value is the fallback for (#3247, FR-020), under its field. */
const FALLBACK: Partial<Record<string, MessageId>> = { max_ci_bounces: "settings.project.kanban.fallbackTask", review_reminder_hours: "settings.project.kanban.fallback" };
const LABEL = "fast_path_label";
const NO_CHECKS = "no_checks_green";
const LABEL_MAX = 50;
type Values = Record<string, string>;

/** What the fields show for a project's own values: empty where it uses the default. */
const fieldsOf = (own: KanbanOverride): Values => {
  const values: Values = Object.fromEntries(NUMBERS.map((f) => [f.name, String((own[f.table] as Record<string, unknown> | undefined)?.[f.name] ?? "")]));
  const green = own.rules?.no_checks_green;
  return { ...values, [LABEL]: own.rules?.fast_path_label ?? "", [NO_CHECKS]: green == null ? "default" : green ? "yes" : "no" };
};

const withinRange = (text: string, min: number, max: number) => text.trim() === "" || (/^\d+$/.test(text.trim()) && Number(text) >= min && Number(text) <= max);

export function ProjectKanbanGroup({ project, beginSave }: { project: RegistryProjectEntry; beginSave(): (list: RegistryProjectEntry[]) => void }) {
  const board = useSnapshot((s) => s.snapshot?.projectBoards?.find((b) => b.project === project.identity));
  return board ? (
    <View style={{ gap: spacing.lg }}>
      <Fields project={project} board={board} beginSave={beginSave} />
      <ApprovalSetting project={project} board={board} beginSave={beginSave} />
    </View>
  ) : null;
}

interface GroupProps {
  project: RegistryProjectEntry;
  board: ProjectBoard;
  beginSave(): (list: RegistryProjectEntry[]) => void;
}

/** Whether a merge needs the owner's approval (FR-049): the owner's own setting, saved at once. Switching it off asks
 *  first, with what the server says that reaches. A coordinator's own value goes before this one (#3247, FR-020). */
function ApprovalSetting({ project, board, beginSave }: GroupProps) {
  const t = useT();
  const owner = useCallerRole() === "owner";
  const { orchestrator } = useApi();
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const preview = useRequest();
  const [asking, setAsking] = useChangingState<ApprovalPreview | null>(null);
  const own = board.overridden_by?.approval ?? [];
  const required = board.require_approval;
  // The question goes away when another window or the feed answers it, or the caller is no owner any more; it
  // must not come back by itself later.
  // Cleared on every change, so an answer that arrived late does not show when the value comes back.
  useEffect(() => {
    setAsking(null);
  }, [required, owner, setAsking]);
  const id = project.identity;
  const ask = () => preview.run(() => orchestrator.previewApproval({ kind: "project", project: id, required: false }), setAsking);
  const refused = failure ?? preview.failure;
  return (
    <View testID={`approval-${id}`} style={{ gap: spacing.xs, alignItems: "flex-start" }}>
      <AppText role="bodyStrong">{t("settings.project.approval.title")}</AppText>
      <AppText role="caption" tone="muted" testID={`approval-state-${id}`}>
        {t(required ? "settings.project.approval.on" : "settings.project.approval.off")}
      </AppText>
      <AppText role="caption" tone="muted" testID={`approval-fallback-${id}`}>
        {t("settings.project.approval.fallback")}
      </AppText>
      {own.length > 0 ? (
        <AppText role="caption" tone="muted" testID={`approval-overridden-${id}`}>
          {t("settings.project.approval.overridden", { names: own.map((c) => c.name).join(", ") })}
        </AppText>
      ) : null}
      {!required && board.rules.no_checks_green ? (
        <AppText role="caption" tone="muted" testID={`approval-no-checks-${id}`}>
          {t("settings.project.approval.noChecks")}
        </AppText>
      ) : null}
      <AppButton
        label={t(required ? "settings.project.approval.switchOff" : "settings.project.approval.switchOn")}
        emphasis="tonal"
        compact
        disabled={busy || preview.busy || !owner}
        testID={`approval-switch-${id}`}
        accessibilityLabel={t(required ? "settings.project.approval.switchOffOf" : "settings.project.approval.switchOnOf", { project: project.name })}
        onPress={() => (required ? ask() : save({ requireApproval: true }))}
      />
      {owner ? null : (
        <AppText role="caption" tone="muted" testID={`approval-why-${id}`}>
          {t("settings.project.approval.ownerOnly")}
        </AppText>
      )}
      {refused ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={`approval-failure-${id}`}>
          {t("settings.saveFailed", { reason: t(refused) })}
        </AppText>
      ) : null}
      {asking && owner && required ? <SwitchOffDialog project={project} beginSave={beginSave} preview={asking} onDismiss={() => setAsking(null)} /> : null}
    </View>
  );
}

/** Names the items now in REVIEW/SHIP: they would merge without anybody's decision. */
function SwitchOffDialog({ project, beginSave, preview, onDismiss }: Omit<GroupProps, "board"> & { preview: ApprovalPreview; onDismiss(): void }) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const waiting = preview.tasks.map((id) => tasks?.find((x) => x.id === id)?.title ?? id);
  const body = [
    waiting.length === 0
      ? t("settings.project.approval.confirmNone")
      : t("settings.project.approval.confirm", { count: waiting.length, items: waiting.join(", ") }),
    ...(preview.no_checks_green.length > 0 ? [t("settings.project.approval.noChecks")] : []),
  ].join(" ");
  return (
    <ConfirmDialog
      title={t("settings.project.approval.confirmTitle", { project: project.name })}
      body={body}
      confirmLabel={t("settings.project.approval.switchOff")}
      cancelLabel={t("decision.cancel")}
      busy={busy}
      failure={failure ? t(failure) : null}
      testID="approval-dialog"
      onDismiss={onDismiss}
      onConfirm={() => save({ requireApproval: false }, onDismiss)}
    />
  );
}

function Fields({ project, board, beginSave }: GroupProps) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const stored = JSON.stringify(fieldsOf(board.own));
  const [values, setValues] = useState<Values>(() => JSON.parse(stored) as Values);
  const [done, setDone] = useState(false);
  // What the orchestrator holds is what the fields show: a save here or in another window follows it.
  useEffect(() => setValues(JSON.parse(stored) as Values), [stored]);
  const set = (name: string, value: string) => {
    setDone(false);
    setValues((v) => ({ ...v, [name]: value }));
  };
  const label = values[LABEL]!.trim();
  const labelOk = [...label].length <= LABEL_MAX;
  const valid = labelOk && NUMBERS.every((f) => withinRange(values[f.name]!, f.min, f.max));
  const submit = () => {
    setDone(false);
    // The save replaces the whole override: the rules without a field here go back as they are.
    const { auto_start, max_waiting_in_plan } = board.own.rules ?? {};
    const own = { limits: {} as Record<string, unknown>, rules: { auto_start, max_waiting_in_plan } as Record<string, unknown> };
    for (const f of NUMBERS) if (values[f.name]!.trim() !== "") own[f.table][f.name] = Number(values[f.name]);
    if (label !== "") own.rules[LABEL] = label;
    if (values[NO_CHECKS] !== "default") own.rules[NO_CHECKS] = values[NO_CHECKS] === "yes";
    save({ kanban: own as KanbanOverride }, () => setDone(true));
  };
  const namesOf = (setting: keyof NonNullable<ProjectBoard["overridden_by"]>) => board.overridden_by?.[setting]?.map((c) => c.name).join(", ");
  const fallback = (name: string) => {
    const base = FALLBACK[name];
    if (!base) return null;
    const names = namesOf(name as "max_ci_bounces" | "review_reminder_hours");
    return (
      <AppText role="caption" tone="muted" testID={`kanban-fallback-${name}-${project.identity}`}>
        {names ? `${t(base)} ${t("settings.project.kanban.overridden", { names })}` : t(base)}
      </AppText>
    );
  };
  // The two without a field here: who sets their own is all there is to say.
  const unfielded = ([["auto_start", "settings.project.kanban.autoStartOwn"], ["max_waiting_in_plan", "settings.project.kanban.maxWaitingOwn"]] as const).map(([setting, id]) => {
    const names = namesOf(setting);
    return names ? (
      <AppText key={setting} role="caption" tone="muted" testID={`kanban-overridden-${setting}-${project.identity}`}>
        {t(id, { names })}
      </AppText>
    ) : null;
  });
  const field = (name: string, title: string, hint: string, ok: boolean, problem: string, numeric: boolean) => (
    <View key={name}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flexGrow: 1, minWidth: FIELD_MIN }}>
          <AppTextField
            dense
            label={title}
            testID={`kanban-${name}-${project.identity}`}
            value={values[name]!}
            onChangeText={(v) => set(name, v)}
            keyboardType={numeric ? "numeric" : "default"}
            autoCapitalize="none"
            error={ok ? undefined : problem}
            helper={hint}
            noteTestID={`kanban-hint-${name}-${project.identity}`}
            disabled={busy}
          />
        </View>
        <AppButton label={t("settings.project.kanban.useDefaultShort")} compact disabled={busy || values[name] === ""} onPress={() => set(name, "")} testID={`kanban-default-${name}-${project.identity}`} accessibilityLabel={t("settings.project.kanban.useDefault", { field: title })} />
      </View>
      {fallback(name)}
    </View>
  );
  return (
    <View style={{ gap: spacing.sm }}>
      {NUMBERS.map((f) =>
        field(
          f.name,
          t(f.label),
          t("settings.project.kanban.range", { min: f.min, max: f.max, value: (board[f.table] as unknown as Record<string, number>)[f.name]! }),
          withinRange(values[f.name]!, f.min, f.max),
          t("settings.project.kanban.invalid", { min: f.min, max: f.max }),
          true,
        ),
      )}
      {field(LABEL, t("settings.project.kanban.fastPathLabel"), t("settings.project.kanban.now", { value: board.rules.fast_path_label }), labelOk, t("settings.project.kanban.invalidLabel"), false)}
      <SelectField
        label={t("settings.project.kanban.noChecksGreen")}
        value={values[NO_CHECKS] as "default" | "yes" | "no"}
        options={(["default", "yes", "no"] as const).map((value) => ({ value, label: t(value === "default" ? "settings.project.kanban.useDefaultShort" : `settings.project.kanban.noChecksGreen.${value}`) }))}
        onChange={(v) => set(NO_CHECKS, v)}
        disabled={busy}
        testID={`kanban-${NO_CHECKS}-${project.identity}`}
      />
      <AppText role="caption" tone="muted">{t("settings.project.kanban.now", { value: t(`settings.project.kanban.noChecksGreen.${board.rules.no_checks_green ? "yes" : "no"}`) })}</AppText>
      <AppText role="caption" tone="muted">{t("settings.project.kanban.cap", { limit: board.global_cap })}</AppText>
      {unfielded}
      <View style={{ flexDirection: "row" }}>
        <AppButton label={t("settings.project.kanban.save", { project: project.name })} emphasis="tonal" compact disabled={busy || !valid || JSON.stringify(values) === stored} onPress={submit} testID={`kanban-save-${project.identity}`} />
      </View>
      {done ? (
        <AppText role="caption" tone="muted" testID={`kanban-saved-${project.identity}`}>
          {t("settings.saved")}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={`project-group-kanban-failure-${project.identity}`}>
          {t("settings.saveFailed", { reason: t(failure) })}
        </AppText>
      ) : null}
    </View>
  );
}
