// One project's card (#2277 US3, FR-013 to FR-015): the project's name and identity in its header,
// and one titled group per setting it has: repository and branch, token, Git author, Jira, default prompt, worker settings, MCP servers,
// environment allowlist and placements, with the project's combined flow, which is only read (#3061). Each group saves on its own, with its own busy state and failure, so a
// refused save in one group leaves the unsaved edits of the others as they are (FR-014). The values
// come from the registry entry as stored (FR-015). A project placed nowhere offers its deletion.
import React, { useState } from "react";
import { View } from "react-native";
import { JIRA_TOKEN_CREDENTIAL, type GithubTokenEntry, type RegistryProjectEntry } from "@micold/protocol";
import { AppButton, AppText, AppTextField } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsCard, SettingsColumns } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { TextLink } from "../../ui/TextLink";
import { useOpenTokenUse } from "../sessions/tokenUse/open";
import { EnvAllowlistEditor } from "./EnvAllowlistEditor";
import { GitAuthorEditor } from "./GitAuthorEditor";
import { ProjectKanbanGroup } from "../coordination/ProjectKanbanGroup";
import { ProjectFlowGroup } from "./ProjectFlowGroup";
import { ProjectMcpGroup } from "./ProjectMcpGroup";
import { ProjectPromptGroup } from "../sessions/ProjectPromptGroup";
import { ProjectRepositories } from "./ProjectRepositories";
import { ProjectSettingsEditor } from "./ProjectSettingsEditor";
import { ImplementationRulesGroup } from "./ImplementationRulesGroup";
import { WorkerSettingsGroup } from "./WorkerSettingsGroup";
import { useGroupSave } from "./useGroupSave";

export type ProjectCardProps = {
  project: RegistryProjectEntry;
  tokens: GithubTokenEntry[];
  /** The token list changed (a mapping moved). */
  onTokens(tokens: GithubTokenEntry[]): void;
  /** A save starts: returns what applies its answer, the registry's new list (dropped when a later save's answer was applied). */
  beginSave(): (list: RegistryProjectEntry[]) => void;
  /** A deletion answered with the new list. */
  onDeleted(list: RegistryProjectEntry[]): void;
  /** The list is stale (a refused deletion): load it again. */
  onRetry(): void;
};

function GroupFailure({ failure, testID }: { failure: MessageId | null; testID: string }) {
  const t = useT();
  return failure ? (
    <AppText role="caption" tone="danger" accessibilityRole="alert" testID={testID}>
      {t(failure)}
    </AppText>
  ) : null;
}

export function ProjectCard({ project: p, tokens, onTokens, beginSave, onDeleted, onRetry }: ProjectCardProps) {
  const t = useT();
  const id = p.identity;
  const group = (name: string) => `project-group-${name}-${id}`;
  // A group's title repeats in every project's card: its region names the project too.
  const named = (title: string) => ({ title, label: t("settings.card.inSection", { title, section: p.name }), headingLevel: 4 });
  return (
    <SettingsCard testID={`orchestrator-project-${id}`} title={p.name} subtitle={id} collapsible>
      {/* Keyed by whether it is placed: a confirmation opened earlier never comes back stale. */}
      <DeleteWhenNowhere key={p.placements.length === 0 ? "nowhere" : "placed"} project={p} onDeleted={onDeleted} onRetry={onRetry} />
      <ProjectTokenUseLink project={p} />
      <SettingsColumns>
        <SettingsCard testID={group("repository")} {...named(t("settings.project.repository.title"))}>
          <RepositoryGroup project={p} part="repository" beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard testID={group("repositories")} {...named(t("settings.project.repositories.title"))} description={t("settings.project.repositories.hint")}>
          <ProjectRepositories project={p} beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard testID={group("token")} {...named(t("settings.project.token.title"))} description={t("settings.orchestratorProjects.hint")}>
          <TokenGroup project={p} tokens={tokens} onTokens={onTokens} beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard testID={group("git")} {...named(t("settings.orchestratorProjects.git.title"))}>
          <GitGroup project={p} beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard testID={group("jira")} {...named(t("settings.jira"))}>
          <RepositoryGroup project={p} part="jira" beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard testID={group("prompt")} {...named(t("settings.project.prompt.title"))} description={t("settings.project.prompt.hint")}>
          <ProjectPromptGroup project={p} beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard weight={4} testID={group("kanban")} {...named(t("settings.project.kanban.title"))} description={t("settings.project.kanban.hint")}>
          <ProjectKanbanGroup project={p} beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard weight={2} testID={group("flow")} {...named(t("settings.project.flow.title"))}>
          <ProjectFlowGroup project={p} tokens={tokens} />
        </SettingsCard>
        <SettingsCard testID={group("workers")} {...named(t("workerSettings.title"))} description={t("workerSettings.hint")}>
          <WorkerSettingsGroup project={id} />
        </SettingsCard>
        <SettingsCard testID={group("rules")} {...named(t("rules.title"))} description={t("rules.hint")}>
          <ImplementationRulesGroup project={id} name={p.name} />
        </SettingsCard>
        <SettingsCard testID={group("mcp")} {...named(t("settings.project.mcp.title"))} description={t("settings.project.mcp.hint")}>
          <ProjectMcpGroup project={p} />
        </SettingsCard>
        <SettingsCard testID={group("env")} {...named(t("settings.orchestratorProjects.env.title"))}>
          <EnvGroup project={p} beginSave={beginSave} />
        </SettingsCard>
        <SettingsCard testID={group("placements")} {...named(t("settings.project.placements.title"))} description={t("settings.project.placements.hint")}>
          <PlacementsGroup project={p} beginSave={beginSave} />
        </SettingsCard>
      </SettingsColumns>
    </SettingsCard>
  );
}

/** The way to the project's token use (#3141), which every role may read. */
export function ProjectTokenUseLink({ project: { identity: id, name } }: { project: RegistryProjectEntry }) {
  const t = useT();
  const open = useOpenTokenUse();
  return <TextLink row testID={`project-token-use-${id}`} label={t("tokenUse.projectLink", { project: name })} href={`/token-use?of=project&id=${encodeURIComponent(id)}`} onPress={() => open({ kind: "project", id })} />;
}

type GroupProps = { project: RegistryProjectEntry; beginSave(): (list: RegistryProjectEntry[]) => void };

function RepositoryGroup({ project, part, beginSave }: GroupProps & { part: "repository" | "jira" }) {
  const { busy, failure, save } = useGroupSave(project, beginSave);
  return (
    <>
      <ProjectSettingsEditor project={project} part={part} headed={false} busy={busy} onSave={(patch) => save(patch)} />
      <GroupFailure failure={failure} testID={`project-group-${part}-failure-${project.identity}`} />
    </>
  );
}

function GitGroup({ project, beginSave }: GroupProps) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const author = project.gitIdentity;
  return (
    <>
      <AppText role="caption" tone="muted">{author ? t("settings.orchestratorProjects.git.current", { name: author.name, email: author.email }) : t("settings.orchestratorProjects.git.none")}</AppText>
      <GitAuthorEditor project={project.name} author={project.gitIdentity} headed={false} busy={busy} onSave={(author, after) => save({ gitIdentity: author }, after)} />
      <GroupFailure failure={failure} testID={`project-group-git-failure-${project.identity}`} />
    </>
  );
}

function EnvGroup({ project, beginSave }: GroupProps) {
  const { busy, failure, save } = useGroupSave(project, beginSave);
  return (
    <>
      <EnvAllowlistEditor project={project.name} names={project.envAllowlist} headed={false} busy={busy} onSave={(names, after) => save({ envAllowlist: names }, after)} />
      <GroupFailure failure={failure} testID={`project-group-env-failure-${project.identity}`} />
    </>
  );
}

function TokenGroup({ project: p, tokens, onTokens, beginSave }: GroupProps & { tokens: GithubTokenEntry[]; onTokens(tokens: GithubTokenEntry[]): void }) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(p, beginSave, onTokens);
  const mapped = tokens.find((tok) => tok.id === p.token);
  const status =
    p.tokenChoice === "mapped" && mapped
      ? t("settings.orchestratorProjects.token", { name: mapped.name })
      : p.tokenChoice === "by_owner"
        ? t("settings.orchestratorProjects.byOwner")
        : p.tokenChoice === "ambiguous"
          ? t("settings.orchestratorProjects.ambiguous")
          : t("settings.orchestratorProjects.noToken");
  return (
    <>
      <AppText testID={`project-token-status-${p.identity}`}>
        {status}
      </AppText>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
        {tokens.map((tok) => (
          <AppButton label={tok.name} emphasis="tonal" selected={p.token === tok.id} key={tok.id} disabled={busy} onPress={() => save({ token: tok.id })} accessibilityLabel={t("settings.orchestratorProjects.use", { token: tok.name, project: p.name })} />
        ))}
        <AppButton label={t("settings.orchestratorProjects.none")} emphasis="tonal" selected={p.token === null} disabled={busy} onPress={() => save({ token: null })} accessibilityLabel={t("settings.orchestratorProjects.clear", { project: p.name })} />
      </View>
      <GroupFailure failure={failure} testID={`project-group-token-failure-${p.identity}`} />
    </>
  );
}

function PlacementsGroup({ project: p, beginSave }: GroupProps) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(p, beginSave);
  const [daemon, setDaemon] = useState("");
  const [path, setPath] = useState("");
  const d = daemon.trim();
  return (
    <>
      {p.placements.length === 0 ? <AppText role="caption" tone="muted">{t("settings.orchestratorProjects.none")}</AppText> : null}
      {p.placements.map((pl) => (
        <View key={`${pl.daemon}\u0000${pl.path}`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <View style={{ flex: 1 }}>
            <AppText>
              {pl.path === "" ? pl.daemon : `${pl.daemon} · ${pl.path}`}
            </AppText>
          </View>
          <AppButton label={t("common.remove")} disabled={busy} onPress={() => save({ placements: p.placements.filter((x) => x !== pl) })} accessibilityLabel={t("settings.orchestratorProjects.removePlacement", { daemon: pl.daemon, project: p.name })} />
        </View>
      ))}
      <AppTextField label={t("settings.orchestratorProjects.daemon", { project: p.name })} value={daemon} onChangeText={setDaemon} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <AppTextField label={t("settings.orchestratorProjects.path", { daemon: d, project: p.name })} value={path} onChangeText={setPath} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <AppButton label={t("settings.orchestratorProjects.addPlacement", { project: p.name })} emphasis="tonal" disabled={busy || d === ""} onPress={() =>
            save({ placements: [...p.placements, { daemon: d, path: path.trim() }] }, () => {
              setDaemon("");
              setPath("");
            })
          } />
      </View>
      <GroupFailure failure={failure} testID={`project-group-placements-failure-${p.identity}`} />
    </>
  );
}

/** A project placed nowhere: says so, and deletes it after a confirmation naming the credentials going with it (M1). */
function DeleteWhenNowhere({ project: p, onDeleted, onRetry }: { project: RegistryProjectEntry; onDeleted(list: RegistryProjectEntry[]): void; onRetry(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [confirming, setConfirming] = useState<string[] | null>(null);
  if (p.placements.length > 0) return null;
  // The credentials only this project uses go with it: the confirmation names them.
  const ask = () =>
    run(
      async () => [
        ...(await orchestrator.listUpstreamCredentials()).filter((u) => u.mappedProjects.length > 0 && u.mappedProjects.every((m) => m === p.identity)).map((u) => u.name),
        ...(p.jiraTokenSaved ? [JIRA_TOKEN_CREDENTIAL] : []),
      ],
      setConfirming,
    );
  return (
    <View style={{ gap: spacing.xs }}>
      <View testID={`orchestrator-project-nowhere-${p.identity}`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1 }}>
          <AppText role="caption" tone="muted">
            {t("settings.orchestratorProjects.placedNowhere")}
          </AppText>
        </View>
        <AppButton label={t("settings.orchestratorProjects.delete", { project: p.name })} disabled={busy} onPress={ask} />
      </View>
      {confirming ? (
        <View testID={`orchestrator-project-delete-confirm-${p.identity}`} style={{ gap: spacing.xs }}>
          <AppText>
            {confirming.length > 0
              ? t("settings.orchestratorProjects.deleteBodyCredentials", { project: p.name, names: confirming.join(", ") })
              : t("settings.orchestratorProjects.deleteBody", { project: p.name })}
          </AppText>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <AppButton label={t("common.cancel")} disabled={busy} onPress={() => setConfirming(null)} />
            <AppButton label={t("settings.orchestratorProjects.deleteConfirm")} emphasis="destructive" disabled={busy} onPress={() =>
                run(
                  () => orchestrator.deleteProject(p.identity, confirming),
                  (list) => {
                    setConfirming(null);
                    onDeleted(list);
                  },
                  // Refused (credentials_changed, still_placed): the confirmation is stale.
                  // Close it and reload, so a retry asks for the credentials again.
                  () => {
                    setConfirming(null);
                    onRetry();
                  },
                )
              } />
          </View>
        </View>
      ) : null}
      <GroupFailure failure={failure} testID={`orchestrator-project-delete-failure-${p.identity}`} />
    </View>
  );
}
