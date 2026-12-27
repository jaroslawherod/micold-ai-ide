// One project's card (#2277 US3, FR-013 to FR-015): the project's name and identity in its header,
// and one titled group per setting it has: repository and branch, token, Git author, Jira, default prompt, worker settings, MCP servers,
// environment allowlist and placements. Each group saves on its own, with its own busy state and failure, so a
// refused save in one group leaves the unsaved edits of the others as they are (FR-014). The values
// come from the registry entry as stored (FR-015). A project placed nowhere offers its deletion.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { JIRA_TOKEN_CREDENTIAL, type GithubTokenEntry, type RegistryProjectEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsCard } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { EnvAllowlistEditor } from "./EnvAllowlistEditor";
import { GitAuthorEditor } from "./GitAuthorEditor";
import { ProjectKanbanGroup } from "../coordination/ProjectKanbanGroup";
import { ProjectMcpGroup } from "./ProjectMcpGroup";
import { ProjectPromptGroup } from "../sessions/ProjectPromptGroup";
import { ProjectRepositories } from "./ProjectRepositories";
import { ProjectSettingsEditor } from "./ProjectSettingsEditor";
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
    <Text accessibilityRole="alert" variant="bodySmall" testID={testID}>
      {t(failure)}
    </Text>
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
      <SettingsCard testID={group("kanban")} {...named(t("settings.project.kanban.title"))} description={t("settings.project.kanban.hint")}>
        <ProjectKanbanGroup project={p} beginSave={beginSave} />
      </SettingsCard>
      <SettingsCard testID={group("workers")} {...named(t("workerSettings.title"))} description={t("workerSettings.hint")}>
        <WorkerSettingsGroup project={id} />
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
    </SettingsCard>
  );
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
      <Text variant="bodySmall">{author ? t("settings.orchestratorProjects.git.current", { name: author.name, email: author.email }) : t("settings.orchestratorProjects.git.none")}</Text>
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
      <Text variant="bodyMedium" testID={`project-token-status-${p.identity}`}>
        {status}
      </Text>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
        {tokens.map((tok) => (
          <Button
            key={tok.id}
            compact
            mode={p.token === tok.id ? "contained" : "outlined"}
            disabled={busy}
            onPress={() => save({ token: tok.id })}
            accessibilityLabel={t("settings.orchestratorProjects.use", { token: tok.name, project: p.name })}
          >
            {tok.name}
          </Button>
        ))}
        <Button
          compact
          mode={p.token === null ? "contained" : "outlined"}
          disabled={busy}
          onPress={() => save({ token: null })}
          accessibilityLabel={t("settings.orchestratorProjects.clear", { project: p.name })}
        >
          {t("settings.orchestratorProjects.none")}
        </Button>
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
      {p.placements.length === 0 ? <Text variant="bodySmall">{t("settings.orchestratorProjects.none")}</Text> : null}
      {p.placements.map((pl) => (
        <View key={`${pl.daemon}\u0000${pl.path}`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <Text variant="bodySmall" style={{ flex: 1 }}>
            {pl.path === "" ? pl.daemon : `${pl.daemon} · ${pl.path}`}
          </Text>
          <Button
            compact
            disabled={busy}
            onPress={() => save({ placements: p.placements.filter((x) => x !== pl) })}
            accessibilityLabel={t("settings.orchestratorProjects.removePlacement", { daemon: pl.daemon, project: p.name })}
          >
            {t("common.remove")}
          </Button>
        </View>
      ))}
      <TextInput
        dense
        label={t("settings.orchestratorProjects.daemon", { project: p.name })}
        accessibilityLabel={t("settings.orchestratorProjects.daemon", { project: p.name })}
        value={daemon}
        onChangeText={setDaemon}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <TextInput
        dense
        label={t("settings.orchestratorProjects.path", { daemon: d, project: p.name })}
        accessibilityLabel={t("settings.orchestratorProjects.path", { daemon: d, project: p.name })}
        value={path}
        onChangeText={setPath}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button
          compact
          disabled={busy || d === ""}
          onPress={() =>
            save({ placements: [...p.placements, { daemon: d, path: path.trim() }] }, () => {
              setDaemon("");
              setPath("");
            })
          }
          accessibilityLabel={t("settings.orchestratorProjects.addPlacement", { project: p.name })}
        >
          {t("settings.orchestratorProjects.addPlacement", { project: p.name })}
        </Button>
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
        <Text variant="bodySmall" style={{ flex: 1 }}>
          {t("settings.orchestratorProjects.placedNowhere")}
        </Text>
        <Button compact disabled={busy} onPress={ask} accessibilityLabel={t("settings.orchestratorProjects.delete", { project: p.name })}>
          {t("settings.orchestratorProjects.delete", { project: p.name })}
        </Button>
      </View>
      {confirming ? (
        <View testID={`orchestrator-project-delete-confirm-${p.identity}`} style={{ gap: spacing.xs }}>
          <Text variant="bodyMedium">
            {confirming.length > 0
              ? t("settings.orchestratorProjects.deleteBodyCredentials", { project: p.name, names: confirming.join(", ") })
              : t("settings.orchestratorProjects.deleteBody", { project: p.name })}
          </Text>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <Button
              compact
              disabled={busy}
              onPress={() =>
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
              }
              accessibilityLabel={t("settings.orchestratorProjects.deleteConfirm")}
            >
              {t("settings.orchestratorProjects.deleteConfirm")}
            </Button>
            <Button compact disabled={busy} onPress={() => setConfirming(null)} accessibilityLabel={t("common.cancel")}>
              {t("common.cancel")}
            </Button>
          </View>
        </View>
      ) : null}
      <GroupFailure failure={failure} testID={`orchestrator-project-delete-failure-${p.identity}`} />
    </View>
  );
}
