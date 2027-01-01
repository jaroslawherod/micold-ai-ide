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
import { AppButton, AppText, AppTextField, SwitchRow } from "../../ui";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { useGroupSave } from "../workspaces/useGroupSave";

/** The whole-number fields, with their ranges (data-model.md, *Kanban configuration*). */
const NUMBERS = [
  { table: "limits", name: "plan", label: "settings.project.kanban.plan", min: 1, max: 100 },
  { table: "limits", name: "implement", label: "settings.project.kanban.implement", min: 1, max: 100 },
  { table: "limits", name: "ci", label: "settings.project.kanban.ci", min: 1, max: 100 },
  { table: "limits", name: "review_ship", label: "settings.project.kanban.reviewShip", min: 1, max: 100 },
  { table: "rules", name: "return_overflow", label: "settings.project.kanban.returnOverflow", min: 0, max: 10 },
  { table: "rules", name: "max_ci_bounces", label: "settings.project.kanban.maxCiBounces", min: 1, max: 20 },
  { table: "rules", name: "review_reminder_hours", label: "settings.project.kanban.reviewReminderHours", min: 1, max: 720 },
  { table: "rules", name: "max_waiting_in_plan", label: "settings.project.kanban.maxWaitingInPlan", min: 1, max: 100 },
] as const satisfies readonly { table: "limits" | "rules"; name: string; label: MessageId; min: number; max: number }[];

/** The narrowest a limit's field gets beside its button, in px. */
const FIELD_MIN = 200;
const LABEL = "fast_path_label";
const NO_CHECKS = "no_checks_green";
const AUTO_START = "auto_start";
const LABEL_MAX = 50;
type Values = Record<string, string>;

/** What the fields show for a project's own values: empty where it uses the default. */
const fieldsOf = (own: KanbanOverride): Values => {
  const values: Values = Object.fromEntries(NUMBERS.map((f) => [f.name, String((own[f.table] as Record<string, unknown> | undefined)?.[f.name] ?? "")]));
  const choice = (on: boolean | null | undefined) => (on == null ? "default" : on ? "yes" : "no");
  return { ...values, [LABEL]: own.rules?.fast_path_label ?? "", [NO_CHECKS]: choice(own.rules?.no_checks_green), [AUTO_START]: choice(own.rules?.auto_start) };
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
        {t(board.require_approval_set ? "settings.project.approval.fallback.own" : "settings.project.approval.fallback.default")}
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
    const own = { limits: {} as Record<string, unknown>, rules: {} as Record<string, unknown> };
    for (const f of NUMBERS) if (values[f.name]!.trim() !== "") own[f.table][f.name] = Number(values[f.name]);
    if (label !== "") own.rules[LABEL] = label;
    if (values[NO_CHECKS] !== "default") own.rules[NO_CHECKS] = values[NO_CHECKS] === "yes";
    if (values[AUTO_START] !== "default") own.rules[AUTO_START] = values[AUTO_START] === "yes";
    save({ kanban: own as KanbanOverride }, () => setDone(true));
  };
  const autoCaption: MessageId =
    values[AUTO_START] !== "default"
      ? "settings.project.kanban.autoStart.own"
      : board.own.rules?.auto_start == null
        ? "settings.project.kanban.autoStart.default"
        : "settings.project.kanban.autoStart.reset";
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
    </View>
  );
  return (
    <View style={{ gap: spacing.sm }}>
      {NUMBERS.map((f) =>
        field(
          f.name,
          t(f.label),
          t((board.own[f.table] as Record<string, unknown> | undefined)?.[f.name] == null ? "settings.project.kanban.range" : "settings.project.kanban.range.own", { min: f.min, max: f.max, value: (board[f.table] as unknown as Record<string, number>)[f.name]! }),
          withinRange(values[f.name]!, f.min, f.max),
          t("settings.project.kanban.invalid", { min: f.min, max: f.max }),
          true,
        ),
      )}
      {field(LABEL, t("settings.project.kanban.fastPathLabel"), t(board.own.rules?.fast_path_label ? "settings.project.kanban.now.own" : "settings.project.kanban.now", { value: board.rules.fast_path_label }), labelOk, t("settings.project.kanban.invalidLabel"), false)}
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        {/* A whole line that shrinks: the caption's own width would push the switch off a phone. */}
        <View style={{ flexBasis: "100%", flexShrink: 1, minWidth: 0 }}>
          <SwitchRow
            label={t("settings.project.kanban.autoStart")}
            caption={t(autoCaption)}
            // With the choice taken back and not saved yet, the global default is not known here.
            value={values[AUTO_START] === "default" ? board.own.rules?.auto_start == null && board.rules.auto_start : values[AUTO_START] === "yes"}
            onChange={(on) => set(AUTO_START, on ? "yes" : "no")}
            disabled={busy}
            testID={`kanban-${AUTO_START}-${project.identity}`}
          />
        </View>
        <AppButton label={t("settings.project.kanban.useDefaultShort")} compact disabled={busy || values[AUTO_START] === "default"} onPress={() => set(AUTO_START, "default")} testID={`kanban-default-${AUTO_START}-${project.identity}`} accessibilityLabel={t("settings.project.kanban.useDefault", { field: t("settings.project.kanban.autoStart") })} />
      </View>
      <SelectField
        label={t("settings.project.kanban.noChecksGreen")}
        value={values[NO_CHECKS] as "default" | "yes" | "no"}
        options={(["default", "yes", "no"] as const).map((value) => ({ value, label: t(value === "default" ? "settings.project.kanban.useDefaultShort" : `settings.project.kanban.noChecksGreen.${value}`) }))}
        onChange={(v) => set(NO_CHECKS, v)}
        disabled={busy}
        testID={`kanban-${NO_CHECKS}-${project.identity}`}
      />
      <AppText role="caption" tone="muted">{t(board.own.rules?.no_checks_green == null ? "settings.project.kanban.now" : "settings.project.kanban.now.own", { value: t(`settings.project.kanban.noChecksGreen.${board.rules.no_checks_green ? "yes" : "no"}`) })}</AppText>
      <AppText role="caption" tone="muted">{t("settings.project.kanban.cap", { limit: board.global_cap })}</AppText>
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
