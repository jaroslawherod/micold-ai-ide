// A project's repositories (#2778 US12, FR-080 to FR-083, FR-090, FR-095): each with its label, URL
// and the harness mark; Add repository; remove after a confirmation; make another the harness; the
// project's warnings. The list is the feed's `projectRepositories` row for the project, so a change
// in another window shows here without a reload (FR-041, SC-014); the registry entry seeds it until
// that row arrives. No timer. A viewer reads and gets no control.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { ProjectWarning, RegistryProjectEntry, RepositoryEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

export function ProjectRepositories({ project, beginSave }: { project: RegistryProjectEntry; /** Numbers a change when it is sent; its answer is applied unless a later one's was (as the other groups). */ beginSave(): (list: RegistryProjectEntry[]) => void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const id = project.identity;
  const live = useSnapshot((s) => s.snapshot?.projectRepositories?.find((r) => r.id === id)?.repositories);
  const repositories: RepositoryEntry[] = live ? live.map((r) => ({ id: r.id, label: r.label, url: r.url ?? null, defaultBranch: r.default_branch ?? null, harness: r.harness })) : project.repositories;
  const [url, setUrl] = useState("");
  const [removing, setRemoving] = useState<RepositoryEntry | null>(null);
  const [warnings, setWarnings] = useState<ProjectWarning[]>([]);
  const { busy, failure, run, clear } = useRequest();
  /** Sends `request` numbered now, and applies its answer through that number. */
  const change = (request: () => Promise<RegistryProjectEntry[]>, after?: () => void) => {
    const apply = beginSave();
    run(request, (list) => {
      after?.();
      apply(list);
    });
  };
  useEffect(() => {
    let current = true;
    orchestrator.listProjectWarnings(id).then(
      (list) => current && setWarnings(list),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator, id]);
  return (
    <View testID={`project-repositories-${id}`} style={{ gap: spacing.sm }}>
      {repositories.map((r) => (
        <View key={r.id} testID={`project-repository-${r.label}`} style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
          <Text variant="bodyMedium">{r.label}</Text>
          <Text variant="bodySmall">{r.url ?? t("settings.project.repositories.noUrl")}</Text>
          {r.harness ? (
            <Text variant="labelMedium" testID={`project-repository-harness-${r.label}`}>
              {t("settings.project.repositories.harness")}
            </Text>
          ) : null}
          {mayChange && !r.harness ? (
            <Button compact disabled={busy} onPress={() => change(() => orchestrator.setProjectHarness(id, r.id))} accessibilityLabel={t("settings.project.repositories.makeHarness", { label: r.label })}>
              {t("settings.project.repositories.makeHarness", { label: r.label })}
            </Button>
          ) : null}
          {/* Offered on every row: the orchestrator refuses the harness and the last one in words (FR-083). */}
          {mayChange ? (
            <>
              <Button compact disabled={busy} onPress={() => (clear(), setRemoving(r))} accessibilityLabel={t("settings.project.repositories.remove", { label: r.label })}>
                {t("settings.project.repositories.remove", { label: r.label })}
              </Button>
            </>
          ) : null}
        </View>
      ))}
      {mayChange ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <TextInput
            style={{ flex: 1 }}
            label={t("settings.project.repositories.url", { project: project.name })}
            accessibilityLabel={t("settings.project.repositories.url", { project: project.name })}
            value={url}
            onChangeText={setUrl}
            autoCapitalize="none"
            autoCorrect={false}
            disabled={busy}
          />
          <Button
            compact
            disabled={busy || url.trim() === ""}
            onPress={() =>
              change(
                () => orchestrator.addProjectRepository(id, url.trim()),
                () => setUrl(""),
              )
            }
          >
            {t("settings.project.repositories.add")}
          </Button>
        </View>
      ) : null}
      {failure && !removing ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`project-repositories-failure-${id}`}>
          {t(failure)}
        </Text>
      ) : null}
      <Text variant="labelLarge">{t("settings.project.repositories.warnings")}</Text>
      <View testID={`project-warnings-${id}`}>
        {warnings.length === 0 ? <Text variant="bodySmall">{t("settings.project.repositories.noWarnings")}</Text> : null}
        {warnings.map((w) => (
          <Text key={`${w.kind}\u0000${w.args.join("\u0000")}`} variant="bodySmall">
            {t("settings.project.repositories.warning", { kind: w.kind, args: w.args.join(", ") })}
          </Text>
        ))}
      </View>
      {removing ? (
        <ConfirmDialog
          title={removing.label}
          body={t("settings.project.repositories.removeConfirm", { label: removing.label, project: project.name })}
          confirmLabel={t("settings.project.repositories.removeYes")}
          destructive
          cancelLabel={t("coordinator.form.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          testID="repository-remove-dialog"
          onDismiss={() => setRemoving(null)}
          onConfirm={() =>
            change(
              () => orchestrator.removeProjectRepository(id, removing.id),
              () => setRemoving(null),
            )
          }
        />
      ) : null}
    </View>
  );
}
