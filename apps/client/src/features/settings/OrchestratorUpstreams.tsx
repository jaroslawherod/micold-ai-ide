// The orchestrator's upstream credentials for the MCP relay (#2175 M16, US12, contracts/client-api.md):
// a named MCP or HTTP server, the header its value goes in, and the value. A value goes one way: its
// field is cleared once saved, and no answer carries it back. A session never holds it: the daemon
// adds the header on the way out. Which projects get which credential is set below the list.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { RegistryProjectEntry, UpstreamEntry } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { SecretInput } from "../../components/SecretInput";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";

const row = { flexDirection: "row", alignItems: "center", gap: spacing.sm } as const;

export function OrchestratorUpstreams() {
  const t = useT();
  const { orchestrator } = useApi();
  const [upstreams, setUpstreams] = useState<UpstreamEntry[] | undefined>();
  const [projects, setProjects] = useState<RegistryProjectEntry[]>([]);
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [header, setHeader] = useState("Authorization");
  const [scheme, setScheme] = useState("Bearer");
  const [value, setValue] = useState("");
  const [replacing, setReplacing] = useState<string | null>(null);
  const [newValue, setNewValue] = useState("");
  const { busy, failure, run } = useRequest();
  useEffect(() => {
    let current = true;
    orchestrator.listUpstreamCredentials().then(
      (list) => current && setUpstreams(list),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    orchestrator.listProjectRegistry().then(
      (list) => current && setProjects(list),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator]);
  const add = () =>
    run(
      () => orchestrator.addUpstreamCredential({ name, url, auth: { header, scheme: scheme.trim() === "" ? null : scheme }, value }),
      (list) => {
        setUpstreams(list);
        setName("");
        setUrl("");
        setValue("");
      },
    );
  const replace = (entry: UpstreamEntry) =>
    run(
      () => orchestrator.replaceUpstreamCredential(entry.name, { value: newValue }),
      (list) => {
        setUpstreams(list);
        setReplacing(null);
        setNewValue("");
      },
    );
  const remove = (entry: UpstreamEntry) => run(() => orchestrator.removeUpstreamCredential(entry.name), setUpstreams);
  const toggle = (project: RegistryProjectEntry, entry: UpstreamEntry) => {
    const used = entry.mappedProjects.includes(project.identity);
    const names = (upstreams ?? []).filter((u) => (u.name === entry.name ? !used : u.mappedProjects.includes(project.identity))).map((u) => u.name);
    run(() => orchestrator.mapProjectUpstreams(project.identity, names), setUpstreams);
  };
  const authText = (entry: UpstreamEntry) => (entry.auth.scheme ? `${entry.auth.header}: ${entry.auth.scheme}` : entry.auth.header);
  return (
    <View testID="settings-orchestrator-upstreams" style={{ gap: spacing.xs }}>
      <Text variant="titleSmall">{t("settings.orchestratorUpstreams.title")}</Text>
      <Text variant="bodySmall">{t("settings.orchestratorUpstreams.hint")}</Text>
      <Text variant="bodySmall" testID="settings-orchestrator-upstreams-security">
        {t("settings.orchestratorUpstreams.security")}
      </Text>
      {upstreams?.length === 0 ? <Text variant="bodyMedium">{t("settings.orchestratorUpstreams.empty")}</Text> : null}
      {(upstreams ?? []).map((entry) => (
        <View key={entry.name} testID={`orchestrator-upstream-${entry.name}`} style={{ gap: spacing.xs }}>
          <View style={row}>
            <Text variant="bodyMedium" style={{ flex: 1 }}>
              {`${entry.name} · ${entry.url} · ${authText(entry)} · ${t(entry.saved ? "settings.orchestratorUpstreams.saved" : "settings.orchestratorTokens.missing")}`}
            </Text>
            <Button compact disabled={busy} onPress={() => { setReplacing(entry.name); setNewValue(""); }} accessibilityLabel={t("settings.orchestratorUpstreams.replace", { name: entry.name })}>
              {t("settings.orchestratorTokens.replaceAction")}
            </Button>
            <Button compact disabled={busy} onPress={() => remove(entry)} accessibilityLabel={t("settings.orchestratorUpstreams.remove", { name: entry.name })}>
              {t("common.remove")}
            </Button>
          </View>
          {entry.mappedProjects.length > 0 ? (
            <Text variant="labelSmall">{t("settings.orchestratorUpstreams.usedBy", { projects: entry.mappedProjects.join(", ") })}</Text>
          ) : null}
          {replacing === entry.name ? (
            <View style={{ gap: spacing.xs }}>
              <SecretInput label={t("settings.orchestratorUpstreams.newValue", { name: entry.name })} value={newValue} onChangeText={setNewValue} disabled={busy} />
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <Button compact disabled={busy} onPress={() => setReplacing(null)}>
                  {t("common.cancel")}
                </Button>
                <Button compact disabled={busy || newValue.trim() === ""} onPress={() => replace(entry)} accessibilityLabel={t("settings.orchestratorUpstreams.saveReplace", { name: entry.name })}>
                  {t("settings.save")}
                </Button>
              </View>
            </View>
          ) : null}
        </View>
      ))}
      <TextInput label={t("settings.orchestratorUpstreams.name")} accessibilityLabel={t("settings.orchestratorUpstreams.name")} value={name} onChangeText={setName} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <TextInput label={t("settings.orchestratorUpstreams.url")} accessibilityLabel={t("settings.orchestratorUpstreams.url")} value={url} onChangeText={setUrl} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <TextInput label={t("settings.orchestratorUpstreams.header")} accessibilityLabel={t("settings.orchestratorUpstreams.header")} value={header} onChangeText={setHeader} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <TextInput label={t("settings.orchestratorUpstreams.scheme")} accessibilityLabel={t("settings.orchestratorUpstreams.scheme")} value={scheme} onChangeText={setScheme} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <SecretInput label={t("settings.orchestratorUpstreams.value")} value={value} onChangeText={setValue} disabled={busy} testID="orchestrator-upstream-value" />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button compact disabled={busy || name.trim() === "" || url.trim() === "" || header.trim() === "" || value.trim() === ""} onPress={add} accessibilityLabel={t("settings.orchestratorUpstreams.add")}>
          {t("settings.orchestratorUpstreams.add")}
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
      {(upstreams?.length ?? 0) > 0 && projects.length > 0 ? (
        <View testID="settings-orchestrator-upstream-projects" style={{ gap: spacing.xs }}>
          <Text variant="titleSmall">{t("settings.orchestratorUpstreams.projects")}</Text>
          {projects.map((project) => (
            <View key={project.identity} testID={`orchestrator-upstream-project-${project.identity}`} style={{ gap: spacing.xs }}>
              <Text variant="bodyMedium">{project.name}</Text>
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
                {(upstreams ?? []).map((entry) => {
                  const used = entry.mappedProjects.includes(project.identity);
                  return (
                    <Button
                      key={entry.name}
                      compact
                      mode={used ? "contained-tonal" : "text"}
                      disabled={busy}
                      onPress={() => toggle(project, entry)}
                      accessibilityLabel={t(used ? "settings.orchestratorUpstreams.stopUsing" : "settings.orchestratorUpstreams.use", { name: entry.name, project: project.name })}
                    >
                      {entry.name}
                    </Button>
                  );
                })}
              </View>
            </View>
          ))}
        </View>
      ) : null}
    </View>
  );
}
