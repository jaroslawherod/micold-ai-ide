// The orchestrator's project registry (#2126 M4, US3, FR-005, SC-001): each project with the token
// it uses; map it to a named token or to none, add a project by its identity, and set the daemons
// that may run it; edit its repository, branch, git author and Jira settings (#2126 M8, FR-026).
// Works with no daemon connected: the registry is the orchestrator's.
// #2277 M1 (FR-003, FR-005 to FR-007): the list follows the sidebar. It reloads when the snapshot's
// project set changes and every 5 s while open, says so with a retry when it cannot load, marks a
// project placed nowhere, and deletes one after a confirmation naming the credentials going with it.
// #2277 M2 (FR-013, FR-014): each project is its own card (`ProjectCard`), each group saving alone.
import React, { useCallback, useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { userProjects, type GithubTokenEntry, type RegistryProjectEntry, type Snapshot } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsCard } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { ProjectCard } from "./ProjectCard";
import { ProjectRepositories } from "./ProjectRepositories";
import { WorkerSettingsGroup } from "./WorkerSettingsGroup";

/** How often the open list reloads (FR-005: a change shows within 5 s). */
export const REGISTRY_POLL_MS = 5_000;

/** The sidebar's project set, as one string that changes when a project is added or forgotten. */
const projectSet = (snapshot: Snapshot | null) =>
  userProjects(snapshot?.projects ?? [])
    .map((p) => `${p.id}\u0000${p.identity ?? ""}`)
    .sort()
    .join("\n");

/** One entry per identity (FR-007): the registry's key is the sidebar project's identity. */
const byIdentity = (list: RegistryProjectEntry[]) => {
  const seen = new Set<string>();
  return list.filter((p) => !seen.has(p.identity) && seen.add(p.identity));
};

type Props = {
  tokens: GithubTokenEntry[];
  /** The token list changed (a mapping moved): the caller shows the new one. */
  onTokens: (tokens: GithubTokenEntry[]) => void;
};

export function OrchestratorProjects({ tokens, onTokens }: Props) {
  const t = useT();
  const { orchestrator } = useApi();
  const [projects, setProjects] = useState<RegistryProjectEntry[] | undefined>();
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [reload, setReload] = useState(0);
  // Bumped when each save starts: a reload that started before it answers with older state and is dropped.
  const saves = useRef(0);
  const sidebar = useSnapshot((s) => projectSet(s.snapshot));
  const [identity, setIdentity] = useState("");
  const { busy, failure, run } = useRequest();
  // Reloaded when the tokens change (a removal clears mappings, an owner changes the choice), when
  // the sidebar's projects change, every REGISTRY_POLL_MS while open, and on a retry.
  useEffect(() => {
    let current = true;
    const started = saves.current;
    orchestrator.listProjectRegistry().then(
      (list) => {
        if (!current || saves.current !== started) return;
        setProjects(byIdentity(list));
        setLoadFailure(null);
      },
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, tokens, sidebar, reload]);
  useEffect(() => {
    const timer = setInterval(() => setReload((n) => n + 1), REGISTRY_POLL_MS);
    return () => clearInterval(timer);
  }, []);
  const retry = useCallback(() => setReload((n) => n + 1), []);
  const onList = useCallback((list: RegistryProjectEntry[]) => {
    saves.current += 1;
    applied.current = issued.current;
    setProjects(byIdentity(list));
  }, []);
  // Each group's save is numbered when it starts; its answer is applied only when no later save's
  // answer was: saves of several groups at once may answer out of order (review A).
  const issued = useRef(0);
  const applied = useRef(0);
  const beginSave = useCallback(() => {
    const seq = ++issued.current;
    saves.current += 1;
    return (list: RegistryProjectEntry[]) => {
      if (seq < applied.current) return;
      applied.current = seq;
      setProjects(byIdentity(list));
    };
  }, []);
  return (
    <View testID="settings-orchestrator-projects" style={{ gap: spacing.md }}>
      <Text variant="bodySmall">{t("settings.project.sectionHint")}</Text>
      {projects?.length === 0 && !loadFailure ? <Text variant="bodyMedium">{t("settings.orchestratorProjects.empty")}</Text> : null}
      {/* A failed reload keeps the last list and its unsaved edits; only a first load that failed shows nothing. */}
      {loadFailure ? (
        <View testID="orchestrator-projects-load-failed" style={{ gap: spacing.xs }}>
          <Text accessibilityRole="alert" variant="bodySmall">
            {t("settings.loadFailed", { reason: t(loadFailure) })}
          </Text>
          <View style={{ flexDirection: "row" }}>
            <Button compact onPress={retry} accessibilityLabel={t("settings.orchestratorProjects.retry")}>
              {t("settings.orchestratorProjects.retry")}
            </Button>
          </View>
        </View>
      ) : null}
      {(projects ?? []).map((p) => (
        <ProjectCard key={p.identity} project={p} tokens={tokens} onTokens={onTokens} beginSave={beginSave} onDeleted={onList} onRetry={retry} />
      ))}
      <SettingsCard testID="orchestrator-project-add" title={t("settings.project.add.title")}>
        <TextInput
          label={t("settings.orchestratorProjects.identity")}
          accessibilityLabel={t("settings.orchestratorProjects.identity")}
          value={identity}
          onChangeText={setIdentity}
          autoCapitalize="none"
          autoCorrect={false}
          disabled={busy}
        />
        <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
          <Button
            compact
            disabled={busy || identity.trim() === ""}
            onPress={() => run(() => orchestrator.updateProject(identity.trim(), {}), (list) => {
              onList(list);
              setIdentity("");
            })}
            accessibilityLabel={t("project.add.action")}
          >
            {t("project.add.action")}
          </Button>
        </View>
        {failure ? (
          <Text accessibilityRole="alert" variant="bodySmall">
            {t(failure)}
          </Text>
        ) : null}
      </SettingsCard>
    </View>
  );
}

/**
 * A viewer's Settings › Projects (#2778 US12 s6, D20): each registry project's repositories group
 * and how its workers run (#2996 FR-031), the harness marked and no control (both hide them for a viewer).
 */
export function ViewerProjectRepositories() {
  const t = useT();
  const { orchestrator } = useApi();
  const [projects, setProjects] = useState<RegistryProjectEntry[]>([]);
  const sidebar = useSnapshot((s) => projectSet(s.snapshot));
  useEffect(() => {
    let current = true;
    orchestrator.listProjectRegistry().then(
      (list) => current && setProjects(byIdentity(list)),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator, sidebar]);
  // A viewer saves nothing: the group offers no control that would number a save.
  const beginSave = useCallback(() => () => undefined, []);
  return (
    <View testID="settings-viewer-projects" style={{ gap: spacing.md }}>
      {projects.map((p) => (
        <React.Fragment key={p.identity}>
          <SettingsCard testID={`project-group-repositories-${p.identity}`} title={p.name} subtitle={p.identity} description={t("settings.project.repositories.title")}>
            <ProjectRepositories project={p} beginSave={beginSave} />
          </SettingsCard>
          <SettingsCard testID={`project-group-workers-${p.identity}`} title={t("workerSettings.title")} label={t("settings.card.inSection", { title: t("workerSettings.title"), section: p.name })} subtitle={p.name} description={t("workerSettings.hint")}>
            <WorkerSettingsGroup project={p.identity} />
          </SettingsCard>
        </React.Fragment>
      ))}
    </View>
  );
}
