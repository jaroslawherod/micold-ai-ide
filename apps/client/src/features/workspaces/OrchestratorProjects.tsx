// The orchestrator's project registry (#2126 M4, US3, FR-005, SC-001): each project with the token
// it uses; map it to a named token or to none, add a project by its identity, and set the daemons
// that may run it; edit its repository, branch, git author and Jira settings (#2126 M8, FR-026).
// Works with no daemon connected: the registry is the orchestrator's.
// #2277 M1 (FR-003, FR-005 to FR-007): the list follows the sidebar. It reloads when the snapshot's
// project set changes and every 5 s while shown (#3109 FR-009), says so with a retry when it cannot load, marks a
// project placed nowhere, and deletes one after a confirmation naming the credentials going with it.
// #2277 M2 (FR-013, FR-014): each project is its own card (`ProjectCard`), each group saving alone.
import React, { useCallback, useEffect, useRef, useState } from "react";
import { focusTestID, scrollToTestID } from "../../platform/scrollTo";
import { View } from "react-native";
import { userProjects, type GithubTokenEntry, type RegistryProjectEntry, type Snapshot } from "@micold/protocol";
import { AppBanner, AppButton, AppLoading, AppText, AppTextField, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsCard } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRead, useReloadOn } from "../../platform/api/useRead";
import { useRequest } from "../../platform/api/useRequest";
import { useShown } from "../../platform/shown";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { ProjectCard, ProjectTokenUseLink } from "./ProjectCard";
import { ProjectRepositories } from "./ProjectRepositories";
import { ImplementationRulesGroup } from "./ImplementationRulesGroup";
import { ProjectFlowGroup } from "./ProjectFlowGroup";
import { WorkerSettingsGroup } from "./WorkerSettingsGroup";

/** How often the list on screen reloads (FR-005: a change shows within 5 s). */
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
  /** The identity of the project whose card is brought into view once it is listed. */
  focus?: string | undefined;
};

export function OrchestratorProjects({ tokens, onTokens, focus }: Props) {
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
  const shown = useShown();
  /** The read under way; one that was dropped is not it any more. */
  const running = useRef<object | null>(null);
  const read = useCallback(() => {
    if (running.current) return;
    const mine = {};
    running.current = mine;
    const started = saves.current;
    const land = (then: () => void) => {
      if (running.current !== mine) return;
      running.current = null;
      then();
    };
    orchestrator.listProjectRegistry().then(
      (list) =>
        land(() => {
          if (saves.current !== started) return;
          setProjects(byIdentity(list));
          setLoadFailure(null);
        }),
      (err: unknown) => land(() => setLoadFailure(errorKeyOf(err))),
    );
  }, [orchestrator]);
  // Read anew when the tokens change (a removal clears mappings, an owner changes the choice), when the
  // sidebar's projects change, and on a retry: a read under way since before is older and is dropped.
  useEffect(
    () => () => {
      running.current = null;
    },
    [read, tokens, sidebar, reload],
  );
  // Read while shown only: at once, also on a return, and every REGISTRY_POLL_MS; never over a read under way,
  // which hiding does not drop.
  useEffect(() => {
    if (!shown) return undefined;
    read();
    const timer = setInterval(read, REGISTRY_POLL_MS);
    return () => clearInterval(timer);
  }, [shown, read, tokens, sidebar, reload]);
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
  // Once per address: a reload of the list must not move the page again.
  const reached = useRef<string | null>(null);
  const listed = focus !== undefined && (projects ?? []).some((p) => p.identity === focus);
  useEffect(() => {
    if (!listed || reached.current === focus) return;
    reached.current = focus!;
    scrollToTestID(`orchestrator-project-${focus}`, "start");
    focusTestID(`orchestrator-project-${focus}-toggle`);
  }, [focus, listed]);
  return (
    <View testID="settings-orchestrator-projects" style={{ gap: spacing.md }}>
      <AppText role="caption" tone="muted">{t("settings.project.sectionHint")}</AppText>
      {projects === undefined && !loadFailure ? <AppLoading testID="orchestrator-projects-loading" label={t("settings.loading", { name: t("settings.orchestratorProjects.title") })} /> : null}
      {projects?.length === 0 && !loadFailure ? <AppText>{t("settings.orchestratorProjects.empty")}</AppText> : null}
      {/* A failed reload keeps the last list and its unsaved edits; only a first load that failed shows nothing. */}
      {loadFailure ? (
        <View testID="orchestrator-projects-load-failed">
          <AppBanner
            tone="error"
            testID="orchestrator-projects-load-failed-banner"
            text={t("settings.loadFailed", { reason: t(loadFailure) })}
            action={{ label: t("settings.orchestratorProjects.retry"), onPress: retry }}
          />
        </View>
      ) : null}
      {(projects ?? []).map((p) => (
        <ProjectCard key={p.identity} project={p} tokens={tokens} onTokens={onTokens} beginSave={beginSave} onDeleted={onList} onRetry={retry} />
      ))}
      <SettingsCard testID="orchestrator-project-add" title={t("settings.project.add.title")}>
        <AppTextField label={t("settings.orchestratorProjects.identity")} value={identity} onChangeText={setIdentity} autoCapitalize="none" autoCorrect={false} disabled={busy} />
        <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
          <AppButton label={t("project.add.action")} emphasis="tonal" disabled={busy || identity.trim() === ""} onPress={() => run(() => orchestrator.updateProject(identity.trim(), {}), (list) => {
              onList(list);
              setIdentity("");
            })} />
        </View>
        {failure ? (
          <AppText role="caption" tone="danger" accessibilityRole="alert">
            {t(failure)}
          </AppText>
        ) : null}
      </SettingsCard>
    </View>
  );
}

/**
 * A viewer's Settings › Projects (#2778 US12 s6, D20): each registry project's repositories group,
 * its combined flow (#3061 FR-023) and how its workers run (#2996 FR-031), the harness marked and no
 * changing control.
 * The list is read again when the sidebar's projects change, and stays on screen meanwhile (#3109 FR-008).
 */
export function ViewerProjectRepositories() {
  const t = useT();
  const { orchestrator } = useApi();
  const read = useRead(useCallback(() => orchestrator.listProjectRegistry().then(byIdentity), [orchestrator]));
  const { value: projects, reload } = read;
  const sidebar = useSnapshot((s) => projectSet(s.snapshot));
  useReloadOn(reload, sidebar);
  // A viewer saves nothing: the group offers no control that would number a save.
  const beginSave = useCallback(() => () => undefined, []);
  return (
    <View testID="settings-viewer-projects" style={{ gap: spacing.md }}>
      <ReadNote read={read} name={t("settings.orchestratorProjects.title")} testID="settings-viewer-projects" onRetry={reload} />
      {projects?.length === 0 ? <AppText>{t("settings.orchestratorProjects.empty")}</AppText> : null}
      {projects?.map((p) => (
        <React.Fragment key={p.identity}>
          <SettingsCard testID={`project-group-repositories-${p.identity}`} title={p.name} subtitle={p.identity} description={t("settings.project.repositories.title")}>
            <ProjectRepositories project={p} beginSave={beginSave} />
            <ProjectTokenUseLink project={p} />
          </SettingsCard>
          <SettingsCard testID={`project-group-flow-${p.identity}`} title={t("settings.project.flow.title")} label={t("settings.card.inSection", { title: t("settings.project.flow.title"), section: p.name })} subtitle={p.name}>
            <ProjectFlowGroup project={p} headingLevel={4} />
          </SettingsCard>
          <SettingsCard testID={`project-group-workers-${p.identity}`} title={t("workerSettings.title")} label={t("settings.card.inSection", { title: t("workerSettings.title"), section: p.name })} subtitle={p.name} description={t("workerSettings.hint")}>
            <WorkerSettingsGroup project={p.identity} />
          </SettingsCard>
          <SettingsCard testID={`project-group-rules-${p.identity}`} title={t("rules.title")} label={t("settings.card.inSection", { title: t("rules.title"), section: p.name })} subtitle={p.name} description={t("rules.hint")}>
            <ImplementationRulesGroup project={p.identity} name={p.name} />
          </SettingsCard>
        </React.Fragment>
      ))}
    </View>
  );
}
