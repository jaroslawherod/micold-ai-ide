// The orchestrator's project registry (#2126 M4, US3, FR-005, SC-001): each project with the token
// it uses; map it to a named token or to none, add a project by its identity, and set the daemons
// that may run it; edit its repository, branch, git author and Jira settings (#2126 M8, FR-026).
// Works with no daemon connected: the registry is the orchestrator's.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { GithubTokenEntry, RegistryPatch, RegistryProjectEntry } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";
import { EnvAllowlistEditor } from "./EnvAllowlistEditor";
import { GitAuthorEditor } from "./GitAuthorEditor";
import { ProjectSettingsEditor } from "./ProjectSettingsEditor";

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
  const [identity, setIdentity] = useState("");
  const [daemon, setDaemon] = useState<Record<string, string>>({});
  const [path, setPath] = useState<Record<string, string>>({});
  const { busy, failure, run } = useRequest();
  // Reloaded when the tokens change: a removal clears mappings, an owner changes the choice.
  useEffect(() => {
    let current = true;
    orchestrator.listProjectRegistry().then(
      (list) => current && setProjects(list),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, tokens]);
  const update = (project: string, patch: RegistryPatch, after?: () => void) =>
    run(
      async () => {
        const list = await orchestrator.updateProject(project, patch);
        if (patch.token !== undefined) onTokens(await orchestrator.listGithubTokens());
        return list;
      },
      (list) => {
        setProjects(list);
        after?.();
      },
    );
  const status = (p: RegistryProjectEntry) => {
    const mapped = tokens.find((tok) => tok.id === p.token);
    if (p.tokenChoice === "mapped" && mapped) return t("settings.orchestratorProjects.token", { name: mapped.name });
    if (p.tokenChoice === "by_owner") return t("settings.orchestratorProjects.byOwner");
    if (p.tokenChoice === "ambiguous") return t("settings.orchestratorProjects.ambiguous");
    return t("settings.orchestratorProjects.noToken");
  };
  return (
    <View testID="settings-orchestrator-projects" style={{ gap: spacing.xs }}>
      <Text variant="titleSmall">{t("settings.orchestratorProjects.title")}</Text>
      <Text variant="bodySmall">{t("settings.orchestratorProjects.hint")}</Text>
      {projects?.length === 0 ? <Text variant="bodyMedium">{t("settings.orchestratorProjects.empty")}</Text> : null}
      {(projects ?? []).map((p) => {
        const d = (daemon[p.identity] ?? "").trim();
        return (
          <View key={p.identity} testID={`orchestrator-project-${p.identity}`} style={{ gap: spacing.xs }}>
            <Text variant="bodyMedium">{`${p.name} · ${status(p)}`}</Text>
            <Text variant="labelSmall">{p.identity}</Text>
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
              {tokens.map((tok) => (
                <Button
                  key={tok.id}
                  compact
                  mode={p.token === tok.id ? "contained" : "outlined"}
                  disabled={busy}
                  onPress={() => update(p.identity, { token: tok.id })}
                  accessibilityLabel={t("settings.orchestratorProjects.use", { token: tok.name, project: p.name })}
                >
                  {tok.name}
                </Button>
              ))}
              <Button
                compact
                mode={p.token === null ? "contained" : "outlined"}
                disabled={busy}
                onPress={() => update(p.identity, { token: null })}
                accessibilityLabel={t("settings.orchestratorProjects.clear", { project: p.name })}
              >
                {t("settings.orchestratorProjects.none")}
              </Button>
            </View>
            <Text variant="bodySmall">
              {p.gitIdentity ? t("settings.orchestratorProjects.git.current", { name: p.gitIdentity.name, email: p.gitIdentity.email }) : t("settings.orchestratorProjects.git.none")}
            </Text>
            <ProjectSettingsEditor project={p} busy={busy} onSave={(patch) => update(p.identity, patch)} />
            <EnvAllowlistEditor project={p.name} names={p.envAllowlist} busy={busy} onSave={(names, after) => update(p.identity, { envAllowlist: names }, after)} />
            <GitAuthorEditor project={p.name} author={p.gitIdentity} busy={busy} onSave={(author, after) => update(p.identity, { gitIdentity: author }, after)} />
            {p.placements.map((pl) => (
              <View key={`${pl.daemon}\u0000${pl.path}`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
                <Text variant="bodySmall" style={{ flex: 1 }}>
                  {pl.path === "" ? pl.daemon : `${pl.daemon} · ${pl.path}`}
                </Text>
                <Button
                  compact
                  disabled={busy}
                  onPress={() => update(p.identity, { placements: p.placements.filter((x) => x !== pl) })}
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
              value={daemon[p.identity] ?? ""}
              onChangeText={(v) => setDaemon({ ...daemon, [p.identity]: v })}
              autoCapitalize="none"
              autoCorrect={false}
              disabled={busy}
            />
            <TextInput
              dense
              label={t("settings.orchestratorProjects.path", { daemon: d, project: p.name })}
              accessibilityLabel={t("settings.orchestratorProjects.path", { daemon: d, project: p.name })}
              value={path[p.identity] ?? ""}
              onChangeText={(v) => setPath({ ...path, [p.identity]: v })}
              autoCapitalize="none"
              autoCorrect={false}
              disabled={busy}
            />
            <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
              <Button
                compact
                disabled={busy || d === ""}
                onPress={() =>
                  update(p.identity, { placements: [...p.placements, { daemon: d, path: (path[p.identity] ?? "").trim() }] }, () => {
                    setDaemon({ ...daemon, [p.identity]: "" });
                    setPath({ ...path, [p.identity]: "" });
                  })
                }
                accessibilityLabel={t("settings.orchestratorProjects.addPlacement", { project: p.name })}
              >
                {t("settings.orchestratorProjects.addPlacement", { project: p.name })}
              </Button>
            </View>
          </View>
        );
      })}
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
          onPress={() => update(identity.trim(), {}, () => setIdentity(""))}
          accessibilityLabel={t("project.add.action")}
        >
          {t("project.add.action")}
        </Button>
      </View>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}
