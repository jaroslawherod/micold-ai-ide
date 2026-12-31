// A project's repositories (#2778 US12, FR-080 to FR-083, FR-090, FR-095): each with its label, URL
// and the harness mark; Add repository; remove after a confirmation; make another the harness; the
// project's warnings. The list is the feed's `projectRepositories` row for the project, so a change
// in another window shows here without a reload (FR-041, SC-014); the registry entry seeds it until
// that row arrives. No timer. A viewer reads and gets no control.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import type { RegistryProjectEntry, RepositoryEntry } from "@micold/protocol";
import { AppButton, AppPill, AppText, AppTextField, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRead } from "../../platform/api/useRead";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

/** The project's repositories as the feed has them, or as `project`'s entry had them until it says. */
export function useProjectRepositories(project: RegistryProjectEntry): RepositoryEntry[] {
  const id = project.identity;
  const live = useSnapshot((s) => s.snapshot?.projectRepositories?.find((r) => r.id === id)?.repositories);
  return live ? live.map((r) => ({ id: r.id, label: r.label, url: r.url ?? null, defaultBranch: r.default_branch ?? null, harness: r.harness })) : project.repositories;
}

export function ProjectRepositories({ project, beginSave }: { project: RegistryProjectEntry; /** Numbers a change when it is sent; its answer is applied unless a later one's was (as the other groups). */ beginSave(): (list: RegistryProjectEntry[]) => void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const id = project.identity;
  const repositories = useProjectRepositories(project);
  const [url, setUrl] = useState("");
  const [removing, setRemoving] = useState<RepositoryEntry | null>(null);
  const read = useRead(useCallback(() => orchestrator.listProjectWarnings(id), [orchestrator, id]));
  const warnings = read.value;
  const { busy, failure, run, clear } = useRequest();
  /** Sends `request` numbered now, and applies its answer through that number. */
  const change = (request: () => Promise<RegistryProjectEntry[]>, after?: () => void) => {
    const apply = beginSave();
    run(request, (list) => {
      after?.();
      apply(list);
    });
  };
  return (
    <View testID={`project-repositories-${id}`} style={{ gap: spacing.sm }}>
      {repositories.map((r) => (
        <View key={r.id} testID={`project-repository-${r.label}`} style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
          <AppText>{r.label}</AppText>
          <AppText role="caption" tone="muted">{r.url ?? t("settings.project.repositories.noUrl")}</AppText>
          {r.harness ? (
            <AppPill label={t("settings.project.repositories.harness")} testID={`project-repository-harness-${r.label}`} />
          ) : null}
          {mayChange && !r.harness ? (
            <AppButton label={t("settings.project.repositories.makeHarness", { label: r.label })} disabled={busy} onPress={() => change(() => orchestrator.setProjectHarness(id, r.id))} />
          ) : null}
          {/* Offered on every row: the orchestrator refuses the harness and the last one in words (FR-083). */}
          {mayChange ? (
            <>
              <AppButton label={t("settings.project.repositories.remove", { label: r.label })} disabled={busy} onPress={() => (clear(), setRemoving(r))} />
            </>
          ) : null}
        </View>
      ))}
      {mayChange ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <View style={{ flex: 1 }}>
            <AppTextField label={t("settings.project.repositories.url", { project: project.name })} value={url} onChangeText={setUrl} autoCapitalize="none" autoCorrect={false} disabled={busy} />
          </View>
          <AppButton label={t("settings.project.repositories.add")} emphasis="tonal" disabled={busy || url.trim() === ""} onPress={() =>
              change(
                () => orchestrator.addProjectRepository(id, url.trim()),
                () => setUrl(""),
              )
            } />
        </View>
      ) : null}
      {failure && !removing ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={`project-repositories-failure-${id}`}>
          {t(failure)}
        </AppText>
      ) : null}
      <AppText role="bodyStrong">{t("settings.project.repositories.warnings")}</AppText>
      <View testID={`project-warnings-${id}`}>
        {/* A viewer's page has no tab whose opening asks again (#3109 FR-007). */}
        <ReadNote read={read} name={t("settings.project.repositories.warnings")} testID={`project-warnings-${id}`} onRetry={mayChange ? undefined : read.reload} />
        {warnings?.length === 0 ? <AppText role="caption" tone="muted">{t("settings.project.repositories.noWarnings")}</AppText> : null}
        {warnings?.map((w) => (
          <AppText role="caption" tone="muted" key={`${w.kind}\u0000${w.args.join("\u0000")}`}>
            {t("settings.project.repositories.warning", { kind: w.kind, args: w.args.join(", ") })}
          </AppText>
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
