// The orchestrator's upstream credentials for the MCP relay (#2175 M16, US12, contracts/client-api.md):
// a named MCP or HTTP server, the header its value goes in, and the value. A value goes one way: its
// field is cleared once saved, and no answer carries it back. A session never holds it: the daemon
// adds the header on the way out. Which projects get which credential is set below the list.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { RegistryProjectEntry, UpstreamEntry } from "@micold/protocol";
import { AppButton, AppText, AppTextField } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { SettingsCard } from "../../ui/SettingsCard";
import { SecretInput } from "../../ui/SecretInput";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";

const row = { flexDirection: "row", alignItems: "center", gap: spacing.sm } as const;

export function OrchestratorUpstreams({ weight }: { weight?: number }) {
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
    <SettingsCard weight={weight} testID="settings-orchestrator-upstreams" title={t("settings.orchestratorUpstreams.title")} description={t("settings.orchestratorUpstreams.hint")}>
      <AppText role="caption" tone="muted" testID="settings-orchestrator-upstreams-security">
        {t("settings.orchestratorUpstreams.security")}
      </AppText>
      {upstreams?.length === 0 ? <AppText>{t("settings.orchestratorUpstreams.empty")}</AppText> : null}
      {(upstreams ?? []).map((entry) => (
        <View key={entry.name} testID={`orchestrator-upstream-${entry.name}`} style={{ gap: spacing.xs }}>
          <View style={row}>
            <View style={{ flex: 1 }}>
              <AppText>
                {`${entry.name} · ${entry.url} · ${authText(entry)} · ${t(entry.saved ? "settings.orchestratorUpstreams.saved" : "settings.orchestratorTokens.missing")}`}
              </AppText>
            </View>
            <AppButton label={t("settings.orchestratorTokens.replaceAction")} disabled={busy} onPress={() => { setReplacing(entry.name); setNewValue(""); }} accessibilityLabel={t("settings.orchestratorUpstreams.replace", { name: entry.name })} />
            <AppButton label={t("common.remove")} disabled={busy} onPress={() => remove(entry)} accessibilityLabel={t("settings.orchestratorUpstreams.remove", { name: entry.name })} />
          </View>
          {entry.mappedProjects.length > 0 ? (
            <AppText role="caption" tone="muted">{t("settings.orchestratorUpstreams.usedBy", { projects: entry.mappedProjects.join(", ") })}</AppText>
          ) : null}
          {replacing === entry.name ? (
            <View style={{ gap: spacing.xs }}>
              <SecretInput label={t("settings.orchestratorUpstreams.newValue", { name: entry.name })} value={newValue} onChangeText={setNewValue} disabled={busy} />
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <AppButton label={t("common.cancel")} disabled={busy} onPress={() => setReplacing(null)} />
                <AppButton label={t("settings.save")} emphasis="tonal" disabled={busy || newValue.trim() === ""} onPress={() => replace(entry)} accessibilityLabel={t("settings.orchestratorUpstreams.saveReplace", { name: entry.name })} />
              </View>
            </View>
          ) : null}
        </View>
      ))}
      <AppTextField label={t("settings.orchestratorUpstreams.name")} value={name} onChangeText={setName} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <AppTextField label={t("settings.orchestratorUpstreams.url")} value={url} onChangeText={setUrl} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <AppTextField label={t("settings.orchestratorUpstreams.header")} value={header} onChangeText={setHeader} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <AppTextField label={t("settings.orchestratorUpstreams.scheme")} value={scheme} onChangeText={setScheme} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <SecretInput label={t("settings.orchestratorUpstreams.value")} value={value} onChangeText={setValue} disabled={busy} testID="orchestrator-upstream-value" />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <AppButton label={t("settings.orchestratorUpstreams.add")} emphasis="tonal" disabled={busy || name.trim() === "" || url.trim() === "" || header.trim() === "" || value.trim() === ""} onPress={add} />
      </View>
      {loadFailure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
      {(upstreams?.length ?? 0) > 0 && projects.length > 0 ? (
        <View testID="settings-orchestrator-upstream-projects" style={{ gap: spacing.xs }}>
          <AppText role="bodyStrong">{t("settings.orchestratorUpstreams.projects")}</AppText>
          {projects.map((project) => (
            <View key={project.identity} testID={`orchestrator-upstream-project-${project.identity}`} style={{ gap: spacing.xs }}>
              <AppText>{project.name}</AppText>
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
                {(upstreams ?? []).map((entry) => {
                  const used = entry.mappedProjects.includes(project.identity);
                  return (
                    <AppButton label={entry.name} key={entry.name} emphasis={used ? "tonal" : "text"} selected={used} disabled={busy} onPress={() => toggle(project, entry)} accessibilityLabel={t(used ? "settings.orchestratorUpstreams.stopUsing" : "settings.orchestratorUpstreams.use", { name: entry.name, project: project.name })} />
                  );
                })}
              </View>
            </View>
          ))}
        </View>
      ) : null}
    </SettingsCard>
  );
}
