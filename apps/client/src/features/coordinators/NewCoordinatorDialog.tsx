// New coordinator, and a coordinator's project selection (#2778 US1, FR-002, FR-005): a name and the
// registry's projects as checkboxes, each with its repository count. An empty name or no project
// ticked is refused here; every server refusal shows in words and changes nothing. The registry is
// read once when the dialog opens, never on a timer (FR-041).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Dialog, Text, TextInput } from "react-native-paper";
import type {
  CoordinatorRow,
  CoordinatorView,
  RegistryProjectEntry,
} from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { AppDialog } from "../../components/AppDialog";
import { Choice } from "../../components/Choice";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";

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
  const [projects, setProjects] = useState<
    RegistryProjectEntry[] | undefined
  >();
  const [name, setName] = useState(editing?.name ?? "");
  const [ticked, setTicked] = useState<Set<string>>(
    () => new Set(editing?.projects ?? []),
  );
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
  const toggle = (identity: string) =>
    setTicked((old) => {
      const next = new Set(old);
      if (!next.delete(identity)) next.add(identity);
      return next;
    });
  const submit = () => {
    if (busy) return;
    if (!editing && name.trim() === "")
      return setLocal("coordinator.form.emptyName");
    if (ticked.size === 0) return setLocal("coordinator.form.noProject");
    setLocal(null);
    const selection = [...ticked].sort();
    run(
      () =>
        editing
          ? orchestrator.setCoordinatorProjects(editing.id, selection)
          : orchestrator.createCoordinator(name.trim(), selection),
      onDone,
    );
  };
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
      testID="new-coordinator-dialog"
      actions={
        <>
          <Button onPress={dismiss} disabled={busy}>
            {t("coordinator.form.cancel")}
          </Button>
          <Button
            onPress={submit}
            disabled={busy || none}
            testID="new-coordinator-submit"
          >
            {editing ? t("settings.save") : t("coordinator.form.create")}
          </Button>
        </>
      }
    >
      <Dialog.Title>
        {editing
          ? t("coordinator.edit.title", { name: editing.name })
          : t("coordinator.new.title")}
      </Dialog.Title>
      <Dialog.Content style={{ gap: spacing.sm }}>
        {editing ? null : (
          <TextInput
            label={t("coordinator.form.name")}
            accessibilityLabel={t("coordinator.form.name")}
            value={name}
            onChangeText={setName}
            autoCapitalize="none"
            autoCorrect={false}
            disabled={busy}
            testID="new-coordinator-name"
          />
        )}
        {none ? (
          <Text variant="bodyMedium">{t("coordinator.form.noProjects")}</Text>
        ) : null}
        {projects && projects.length > 0 ? (
          <>
            <Text variant="labelLarge">{t("coordinator.form.projects")}</Text>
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
        {shown ? (
          <Text
            accessibilityRole="alert"
            variant="bodySmall"
            testID="new-coordinator-failure"
          >
            {t(shown)}
          </Text>
        ) : null}
      </Dialog.Content>
    </AppDialog>
  );
}
