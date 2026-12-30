// New coordinator, and a coordinator's project selection (#2778 US1, FR-002, FR-005): a name and the
// registry's projects as checkboxes, each with its repository count. An empty name or no project
// ticked is refused here; every server refusal shows in words and changes nothing. The registry is
// read once when the dialog opens, never on a timer (FR-041).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { ApiError } from "@micold/protocol";
import type {
  CoordinatorChoicesWire,
  CoordinatorRow,
  CoordinatorView,
  RegistryProjectEntry,
} from "@micold/protocol";
import { SessionChoicePickers } from "../sessions/transcript/SessionChoicePickers";
import { useApi } from "../../platform/api/ApiProvider";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { AppTextField } from "../../ui/AppTextField";
import { Choice } from "../../ui/Choice";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

const CHOICES = ["model", "effort", "worker_model", "worker_effort"] as const;

export interface NewCoordinatorDialogProps {
  /** Editing an existing coordinator's selection; absent: a new one. */
  editing?: CoordinatorView;
  onDismiss(): void;
  onDone(row: CoordinatorRow): void;
}

export function NewCoordinatorDialog({
  editing,
  onDismiss,
  onDone,
}: NewCoordinatorDialogProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const defaults = useSnapshot((s) => s.snapshot?.defaultModels);
  const [projects, setProjects] = useState<
    RegistryProjectEntry[] | undefined
  >();
  const [name, setName] = useState(editing?.name ?? "");
  const [ticked, setTicked] = useState<Set<string>>(
    () => new Set(editing?.projects ?? []),
  );
  const [choices, setChoices] = useState<CoordinatorChoicesWire>(
    () => editing?.choices ?? {},
  );
  // Whether the user toggled a project: an edit of the model alone leaves the selection be.
  const [touched, setTouched] = useState(false);
  const [local, setLocal] = useState<MessageId | null>(null);
  const { busy, failure, run } = useRequest();
  useEffect(() => {
    let current = true;
    orchestrator.listProjectRegistry().then(
      (list) => {
        if (!current) return;
        setProjects(list);
        // A project removed from the registry since cannot be shown, so it is not kept ticked (it would refuse every save).
        setTicked(
          (old) =>
            new Set([...old].filter((p) => list.some((e) => e.identity === p))),
        );
      },
      () => current && setProjects([]),
    );
    return () => {
      current = false;
    };
  }, [orchestrator]);
  const toggle = (identity: string) => (
    setTouched(true),
    setTicked((old) => {
      const next = new Set(old);
      if (!next.delete(identity)) next.add(identity);
      return next;
    })
  );
  const submit = () => {
    if (busy) return;
    if (!editing && name.trim() === "")
      return setLocal("coordinator.form.emptyName");
    if (ticked.size === 0 && (!editing || touched || !picksChanged(editing)))
      return setLocal("coordinator.form.noProject");
    setLocal(null);
    const selection = [...ticked].sort();
    run(() => (editing ? save(editing, selection) : create(selection)), onDone);
  };
  const create = (selection: string[]) =>
    CHOICES.some((k) => choices[k])
      ? orchestrator.createCoordinator(name.trim(), selection, choices)
      : orchestrator.createCoordinator(name.trim(), selection);
  const picksChanged = (of: CoordinatorView) =>
    CHOICES.some((k) => (choices[k] ?? null) !== (of.choices?.[k] ?? null));
  // Only what changed is sent; a save that changed nothing sends the projects, as before (#2811).
  const save = async (of: CoordinatorView, selection: string[]) => {
    const picked = picksChanged(of);
    const moved = touched && selection.join("\n") !== of.projects.join("\n");
    const projected = moved || !picked ? await orchestrator.setCoordinatorProjects(of.id, selection) : null;
    // No confirmation is offered here yet (#3247, T012).
    if (projected?.outcome === "confirmation_outdated") throw new ApiError("refused", "confirmation_outdated");
    return picked ? orchestrator.setCoordinatorChoices(of.id, choices) : projected!.row;
  };
  const pickers = (testID: string, model: "model" | "worker_model", effort: "effort" | "worker_effort") => (
    <SessionChoicePickers
      t={t}
      testID={testID}
      model={choices[model]}
      effort={choices[effort]}
      named={model === "model" ? defaults?.coordinator : defaults?.worker}
      onModel={(v) => setChoices((old) => ({ ...old, [model]: v }))}
      onEffort={(v) => setChoices((old) => ({ ...old, [effort]: v }))}
      disabled={busy}
    />
  );
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const shown = local ?? failure;
  const none = projects !== undefined && projects.length === 0;
  return (
    <AppDialog
      visible
      onDismiss={dismiss}
      busy={busy}
      title={editing ? t("coordinator.edit.title", { name: editing.name }) : t("coordinator.new.title")}
      testID="new-coordinator-dialog"
      actions={
        <>
          <AppButton label={t("coordinator.form.cancel")} onPress={dismiss} disabled={busy} />
          <AppButton
            label={editing ? t("settings.save") : t("coordinator.form.create")}
            emphasis="primary"
            onPress={submit}
            disabled={busy || (none && !editing)}
            testID="new-coordinator-submit"
          />
        </>
      }
    >
      {editing ? null : (
        <AppTextField
          label={t("coordinator.form.name")}
          value={name}
          onChangeText={setName}
          autoCapitalize="none"
          autoCorrect={false}
          disabled={busy}
          testID="new-coordinator-name"
        />
      )}
      {none ? (
        <AppText>{t("coordinator.form.noProjects")}</AppText>
      ) : null}
      {projects && projects.length > 0 ? (
        <>
          <AppText role="label">{t("coordinator.form.projects")}</AppText>
          <View testID="new-coordinator-projects">
            {projects.map((p) => (
              <Choice
                key={p.identity}
                role="checkbox"
                checked={ticked.has(p.identity)}
                onPress={() => toggle(p.identity)}
                disabled={busy}
                label={`${p.name} (${t("coordinator.form.repositoryCount", { count: Math.max(p.repositories.length, 1) })})`}
              />
            ))}
          </View>
        </>
      ) : null}
      <AppText role="label">{t("coordinator.form.ownChoices")}</AppText>
      {pickers("coordinator-own-choices", "model", "effort")}
      <AppText role="label">{t("coordinator.form.workerChoices")}</AppText>
      {pickers("coordinator-worker-choices", "worker_model", "worker_effort")}
      {shown ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="new-coordinator-failure">
          {t(shown)}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
