// A project's own limits and rules of its board (#2814 US6, FR-012): each field is the project's own
// value, or empty for the installation's default, which the text under it names. The values that hold
// come through the feed (`projectBoards`), so a change shows in every window. The orchestrator checks
// the ranges too and refuses `invalid_kanban`.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, HelperText, Text, TextInput } from "react-native-paper";
import type { KanbanOverride, ProjectBoard, RegistryProjectEntry } from "@micold/protocol";
import { useCallerRole, useChangingState } from "../../platform/api/useMayChange";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { SelectField } from "../../ui/SelectField";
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
] as const satisfies readonly { table: "limits" | "rules"; name: string; label: MessageId; min: number; max: number }[];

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

/** Whether a merge needs the owner's approval (FR-049): the owner's own setting, saved at once. Switching it off asks first. */
function ApprovalSetting({ project, board, beginSave }: GroupProps) {
  const t = useT();
  const owner = useCallerRole() === "owner";
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const [asking, setAsking] = useChangingState(false);
  const required = board.require_approval;
  // The question goes away when another window or the feed answers it, or the caller is no owner any more; it
  // must not come back by itself later.
  useEffect(() => {
    if (!required || !owner) setAsking(false);
  }, [required, owner, setAsking]);
  const id = project.identity;
  return (
    <View testID={`approval-${id}`} style={{ gap: spacing.xs, alignItems: "flex-start" }}>
      <Text variant="titleSmall">{t("settings.project.approval.title")}</Text>
      <Text variant="bodySmall" testID={`approval-state-${id}`}>
        {t(required ? "settings.project.approval.on" : "settings.project.approval.off")}
      </Text>
      {!required && board.rules.no_checks_green ? (
        <Text variant="bodySmall" testID={`approval-no-checks-${id}`}>
          {t("settings.project.approval.noChecks")}
        </Text>
      ) : null}
      <Button
        mode="outlined"
        compact
        disabled={busy || !owner}
        testID={`approval-switch-${id}`}
        accessibilityLabel={t(required ? "settings.project.approval.switchOffOf" : "settings.project.approval.switchOnOf", { project: project.name })}
        onPress={() => (required ? setAsking(true) : save({ requireApproval: true }))}
      >
        {t(required ? "settings.project.approval.switchOff" : "settings.project.approval.switchOn")}
      </Button>
      {owner ? null : (
        <Text variant="bodySmall" testID={`approval-why-${id}`}>
          {t("settings.project.approval.ownerOnly")}
        </Text>
      )}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`approval-failure-${id}`}>
          {t("settings.saveFailed", { reason: t(failure) })}
        </Text>
      ) : null}
      {asking && owner && required ? <SwitchOffDialog project={project} board={board} beginSave={beginSave} onDismiss={() => setAsking(false)} /> : null}
    </View>
  );
}

/** Names the items now in REVIEW/SHIP: they would merge without anybody's decision. */
function SwitchOffDialog({ project, board, beginSave, onDismiss }: GroupProps & { onDismiss(): void }) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const waiting = (tasks ?? []).filter((x) => x.project === project.identity && x.phase === "review_ship");
  const body = [
    waiting.length === 0
      ? t("settings.project.approval.confirmNone")
      : t("settings.project.approval.confirm", { count: waiting.length, items: waiting.map((x) => x.title).join(", ") }),
    ...(board.rules.no_checks_green ? [t("settings.project.approval.noChecks")] : []),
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
    save({ kanban: own as KanbanOverride }, () => setDone(true));
  };
  const field = (name: string, title: string, hint: string, ok: boolean, problem: string, numeric: boolean) => (
    <View key={name}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <TextInput
          dense
          style={{ flexGrow: 1, minWidth: 200 }}
          label={title}
          accessibilityLabel={title}
          testID={`kanban-${name}-${project.identity}`}
          value={values[name]}
          onChangeText={(v) => set(name, v)}
          inputMode={numeric ? "numeric" : "text"}
          autoCapitalize="none"
          error={!ok}
          disabled={busy}
        />
        <Button compact disabled={busy || values[name] === ""} onPress={() => set(name, "")} testID={`kanban-default-${name}-${project.identity}`} accessibilityLabel={t("settings.project.kanban.useDefault", { field: title })}>
          {t("settings.project.kanban.useDefaultShort")}
        </Button>
      </View>
      <HelperText type={ok ? "info" : "error"} testID={`kanban-hint-${name}-${project.identity}`}>
        {ok ? hint : problem}
      </HelperText>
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
      <Text variant="bodySmall">{t("settings.project.kanban.now", { value: t(`settings.project.kanban.noChecksGreen.${board.rules.no_checks_green ? "yes" : "no"}`) })}</Text>
      <Text variant="bodySmall">{t("settings.project.kanban.cap", { limit: board.global_cap })}</Text>
      <View style={{ flexDirection: "row" }}>
        <Button mode="outlined" compact disabled={busy || !valid || JSON.stringify(values) === stored} onPress={submit} testID={`kanban-save-${project.identity}`}>
          {t("settings.project.kanban.save", { project: project.name })}
        </Button>
      </View>
      {done ? (
        <Text testID={`kanban-saved-${project.identity}`} variant="bodySmall">
          {t("settings.saved")}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`project-group-kanban-failure-${project.identity}`}>
          {t("settings.saveFailed", { reason: t(failure) })}
        </Text>
      ) : null}
    </View>
  );
}
