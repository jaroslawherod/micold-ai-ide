// The orchestrator's project registry (#2126 M4, US3, FR-005, SC-001): each project with the token
// it uses; map it to a named token or to none, add a project by its identity, and set the daemons
// that may run it; edit its repository, branch, git author and Jira settings (#2126 M8, FR-026).
// Works with no daemon connected: the registry is the orchestrator's.
// #2277 M1 (FR-003, FR-005 to FR-007): the list follows the sidebar. It reloads when the snapshot's
// project set changes and every 5 s while open, says so with a retry when it cannot load, marks a
// project placed nowhere, and deletes one after a confirmation naming the credentials going with it.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { GithubTokenEntry, RegistryPatch, RegistryProjectEntry, Snapshot } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { EnvAllowlistEditor } from "./EnvAllowlistEditor";
import { GitAuthorEditor } from "./GitAuthorEditor";
import { ProjectSettingsEditor } from "./ProjectSettingsEditor";

/** How often the open list reloads (FR-005: a change shows within 5 s). */
export const REGISTRY_POLL_MS = 5_000;

/** The sidebar's project set, as one string that changes when a project is added or forgotten. */
const projectSet = (snapshot: Snapshot | null) =>
  (snapshot?.projects ?? [])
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
  const [deleting, setDeleting] = useState<{ identity: string; credentials: string[] } | null>(null);
  const sidebar = useSnapshot((s) => projectSet(s.snapshot));
  const [identity, setIdentity] = useState("");
  const [daemon, setDaemon] = useState<Record<string, string>>({});
  const [path, setPath] = useState<Record<string, string>>({});
  const { busy, failure, run } = useRequest();
  // Reloaded when the tokens change (a removal clears mappings, an owner changes the choice), when
  // the sidebar's projects change, every REGISTRY_POLL_MS while open, and on a retry.
  useEffect(() => {
    let current = true;
    orchestrator.listProjectRegistry().then(
      (list) => {
        if (!current) return;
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
  // The credentials only this project uses go with it: the confirmation names them.
  const askDelete = (identity: string) =>
    run(
      async () => (await orchestrator.listUpstreamCredentials()).filter((u) => u.mappedProjects.length > 0 && u.mappedProjects.every((m) => m === identity)).map((u) => u.name),
      (credentials) => setDeleting({ identity, credentials }),
    );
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
      {(projects ?? []).map((p) => {
        const d = (daemon[p.identity] ?? "").trim();
        const nowhere = p.placements.length === 0;
        const confirming = deleting?.identity === p.identity ? deleting : null;
        return (
          <View key={p.identity} testID={`orchestrator-project-${p.identity}`} style={{ gap: spacing.xs }}>
            <Text variant="bodyMedium">{`${p.name} · ${status(p)}`}</Text>
            <Text variant="labelSmall">{p.identity}</Text>
            {nowhere ? (
              <View testID={`orchestrator-project-nowhere-${p.identity}`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
                <Text variant="bodySmall" style={{ flex: 1 }}>
                  {t("settings.orchestratorProjects.placedNowhere")}
                </Text>
                <Button compact disabled={busy} onPress={() => askDelete(p.identity)} accessibilityLabel={t("settings.orchestratorProjects.delete", { project: p.name })}>
                  {t("settings.orchestratorProjects.delete", { project: p.name })}
                </Button>
              </View>
            ) : null}
            {confirming ? (
              <View testID={`orchestrator-project-delete-confirm-${p.identity}`} style={{ gap: spacing.xs }}>
                <Text variant="bodyMedium">
                  {confirming.credentials.length > 0
                    ? t("settings.orchestratorProjects.deleteBodyCredentials", { project: p.name, names: confirming.credentials.join(", ") })
                    : t("settings.orchestratorProjects.deleteBody", { project: p.name })}
                </Text>
                <View style={{ flexDirection: "row", gap: spacing.sm }}>
                  <Button
                    compact
                    disabled={busy}
                    onPress={() =>
                      run(
                        () => orchestrator.deleteProject(p.identity, confirming.credentials),
                        (list) => {
                          setDeleting(null);
                          setProjects(byIdentity(list));
                        },
                        // Refused (credentials_changed, still_placed): the confirmation is stale.
                        // Close it and reload, so a retry asks for the credentials again.
                        () => {
                          setDeleting(null);
                          retry();
                        },
                      )
                    }
                    accessibilityLabel={t("settings.orchestratorProjects.deleteConfirm")}
                  >
                    {t("settings.orchestratorProjects.deleteConfirm")}
                  </Button>
                  <Button compact disabled={busy} onPress={() => setDeleting(null)} accessibilityLabel={t("common.cancel")}>
                    {t("common.cancel")}
                  </Button>
                </View>
              </View>
            ) : null}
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
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}
